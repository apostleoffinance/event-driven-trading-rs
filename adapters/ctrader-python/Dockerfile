FROM python:3.12-slim
ENV PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1
WORKDIR /opt/edgenest/ctrader
COPY pyproject.toml README.md ./
COPY ctrader_adapter ./ctrader_adapter
RUN pip install --no-cache-dir ".[ctrader-sdk]"
RUN useradd --system --uid 10001 --create-home edgenest && mkdir -p /var/lib/edgenest/ctrader && chown -R edgenest:edgenest /var/lib/edgenest
USER edgenest
VOLUME ["/var/lib/edgenest/ctrader"]
CMD ["edgenest-ctrader-worker"]
