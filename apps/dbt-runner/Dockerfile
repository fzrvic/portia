FROM python:3.12-slim
WORKDIR /app
COPY apps/dbt-runner/pyproject.toml ./
RUN pip install --no-cache-dir "temporalio>=1.8,<2" "prometheus-client>=0.21,<1" "boto3>=1.35,<2" "duckdb>=1.1,<2" "dbt-core>=1.8,<2" "dbt-duckdb>=1.8,<2"
RUN python -c "import duckdb; connection = duckdb.connect(); connection.execute('INSTALL httpfs'); connection.execute('INSTALL ducklake'); connection.close()"
COPY apps/dbt-runner/platform_packages.yml /app/platform_packages/packages.yml
COPY apps/dbt-runner/platform_dbt_project.yml /app/platform_packages/dbt_project.yml
RUN dbt deps --project-dir /app/platform_packages
COPY apps/dbt-runner/app.py ./
COPY apps/dbt-runner/runner_contracts.py ./
COPY apps/dbt-runner/runner_ports.py ./
COPY apps/dbt-runner/runner_execution.py ./
COPY apps/dbt-runner/run_worktree.py ./
COPY apps/dbt-runner/runner_config.py ./
COPY apps/dbt-runner/object_storage.py ./
COPY apps/dbt-runner/runner_validation.py ./
COPY apps/dbt-runner/project_layout.py ./
COPY apps/dbt-runner/platform_packages.py ./
COPY apps/dbt-runner/lake_catalog.py ./
COPY apps/dbt-runner/runner_limits.py ./
COPY apps/dbt-runner/temporal_worker.py ./
CMD ["python", "temporal_worker.py"]
