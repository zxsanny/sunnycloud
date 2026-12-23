# Black-box test consumer (tests/compose.test.yml). No SUT sources or internal imports: only the wire.
# Two targets: `android` (profile android-emu: the consumer plus the emulator's libraries) and `consumer`,
# the last one and so the default.
FROM python:3.13-slim@sha256:d0a9e379c0c588befb0e427db17ca9731751d281f32c6cb1a90a1277b680bdad AS base

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1 \
    PIP_DISABLE_PIP_VERSION_CHECK=1 \
    PYTHONPATH=/app/plugin

WORKDIR /app
COPY requirements.txt ./
RUN pip install --verbose -r requirements.txt

COPY e2e_report.py ./plugin/
COPY pytest.ini conftest.py stackkit.py mediakit.py fdkit.py jobkit.py blockkit.py ./
COPY selftests ./selftests
COPY suites ./suites
# The host's umask (007 here) would leave the copied files unreadable for the unprivileged user below.
RUN chmod -R a+rX /app

# The emulator, adb and the system images are the host's Android SDK, mounted read-only; only their libraries are here.
FROM base AS android
RUN apt-get update && apt-get install -y --no-install-recommends openssl \
      libx11-6 libxcb1 libgl1 libpulse0 libnss3 libxkbfile1 libdbus-1-3 \
    && rm -rf /var/lib/apt/lists/*
COPY android ./android
RUN chmod -R a+rX /app
ENTRYPOINT ["bash", "/app/android/run-in-container.sh"]

FROM base AS consumer
USER 10004:10004
CMD ["pytest", "-v", "--tb=short", "-p", "e2e_report"]
