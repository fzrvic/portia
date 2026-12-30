FROM python:3.12-slim

WORKDIR /app

COPY apps/orchestrator/pyproject.toml apps/orchestrator/requirements.lock ./
RUN pip install --no-cache-dir -r requirements.lock

COPY apps/orchestrator/portia_orchestrator ./portia_orchestrator
RUN pip install --no-cache-dir --no-deps .

ENV PYTHONUNBUFFERED=1

CMD ["python", "-m", "portia_orchestrator.worker"]
