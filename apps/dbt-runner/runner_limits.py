"""Resource limits for the untrusted dbt child process."""
import os
import asyncio

from runner_ports import ProcessResult


MEBIBYTE = 1024 * 1024
# dbt, DuckDB, and Python map shared libraries and allocator arenas into their
# virtual address space. Keep this above the runner's physical cgroup limit: the
# latter enforces actual memory consumption, while this still stops unbounded
# address-space allocation.
DEFAULT_MEMORY_LIMIT_MB = 4096
DEFAULT_TIMEOUT_SECONDS = 25 * 60


def configured_memory_limit_bytes(value: str | None = None) -> int:
    value = value if value is not None else os.environ.get("DBT_RUN_MEMORY_LIMIT_MB")
    if value is None:
        return DEFAULT_MEMORY_LIMIT_MB * MEBIBYTE
    try:
        megabytes = int(value)
    except ValueError as error:
        raise ValueError("DBT_RUN_MEMORY_LIMIT_MB must be a whole number") from error
    if not 256 <= megabytes <= 8192:
        raise ValueError("DBT_RUN_MEMORY_LIMIT_MB must be between 256 and 8192")
    return megabytes * MEBIBYTE


def configured_timeout_seconds(value: str | None = None) -> int:
    value = value if value is not None else os.environ.get("DBT_RUN_TIMEOUT_SECONDS")
    if value is None:
        return DEFAULT_TIMEOUT_SECONDS
    try:
        seconds = int(value)
    except ValueError as error:
        raise ValueError("DBT_RUN_TIMEOUT_SECONDS must be a whole number") from error
    if not 1 <= seconds <= DEFAULT_TIMEOUT_SECONDS:
        raise ValueError("DBT_RUN_TIMEOUT_SECONDS must be between 1 and 1500")
    return seconds


def memory_limit_preexec(limit_bytes: int):
    """Return a POSIX subprocess hook which caps dbt virtual memory."""
    def apply_limit() -> None:
        import resource

        _soft, hard = resource.getrlimit(resource.RLIMIT_AS)
        target = min(limit_bytes, hard) if hard != resource.RLIM_INFINITY else limit_bytes
        resource.setrlimit(resource.RLIMIT_AS, (target, target))

    return apply_limit


async def run_limited_process(command: list[str], timeout_seconds: int, memory_limit_bytes: int):
    """Run a dbt child with limits and report whether its deadline elapsed."""
    process = await asyncio.create_subprocess_exec(
        *command,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.PIPE,
        preexec_fn=memory_limit_preexec(memory_limit_bytes),
    )
    try:
        stdout, stderr = await asyncio.wait_for(process.communicate(), timeout=timeout_seconds)
        return stdout, stderr, process.returncode, False
    except (asyncio.TimeoutError, asyncio.CancelledError) as error:
        process.kill()
        await process.wait()
        if isinstance(error, asyncio.CancelledError):
            raise
        return b"", b"", process.returncode, True


class LimitedDbtProcessRunner:
    async def run(self, command: list[str]) -> ProcessResult:
        timeout_seconds = configured_timeout_seconds()
        memory_limit_bytes = configured_memory_limit_bytes()
        stdout, stderr, returncode, timed_out = await run_limited_process(
            command, timeout_seconds, memory_limit_bytes
        )
        return ProcessResult(stdout, stderr, returncode, timed_out)
