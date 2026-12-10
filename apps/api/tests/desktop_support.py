"""Standard-library transport and polling for the native desktop JSON-lines adapter."""
import concurrent.futures
import json
from pathlib import Path
import subprocess
import threading
import time


class EngineSession:
    def __init__(self, executable: Path, root: Path, runtime: Path | str = "unused", extensions: Path | None = None):
        command = [str(executable), str(root), str(runtime)]
        if extensions is not None:
            command.append(str(extensions))
        self.process = subprocess.Popen(command,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8")
        self.reader = concurrent.futures.ThreadPoolExecutor(max_workers=1)
        self.lock = threading.Lock()
        self.sequence = 0

    def call(self, operation, **arguments):
        with self.lock:
            self.sequence += 1
            identifier = str(self.sequence)
            self.process.stdin.write(json.dumps({"version": 1, "id": identifier,
                "request": {"operation": operation, **arguments}}) + "\n")
            self.process.stdin.flush()
            future = self.reader.submit(self.process.stdout.readline)
            try:
                line = future.result(timeout=10)
            except BaseException:
                self.crash()
                raise
            if not line:
                raise RuntimeError("Desktop engine disconnected: " + self.process.stderr.read())
            response = json.loads(line)
            if response.get("id") != identifier or response.get("version") != 1:
                raise AssertionError(response)
            if "error" in response:
                raise RuntimeError(response["error"])
            return response["result"]

    def wait_task(self, workspace_id, task_id, predicate=None, timeout=15):
        predicate = predicate or (lambda task: task["status"] in {"COMPLETED", "FAILED", "CANCELLED"})
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            task = self.call("get_task", workspace_id=workspace_id, task_id=task_id)
            if predicate(task):
                return task
            time.sleep(0.025)
        raise AssertionError(f"Task did not reach expected state: {task}")

    def crash(self):
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait(timeout=10)

    def close(self):
        if self.process.poll() is None:
            self.process.stdin.close()
            try:
                self.process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.crash()
                raise
            if self.process.returncode:
                raise RuntimeError(self.process.stderr.read())
        for stream in (self.process.stdin, self.process.stdout, self.process.stderr):
            stream.close()
        self.reader.shutdown(wait=True)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()
