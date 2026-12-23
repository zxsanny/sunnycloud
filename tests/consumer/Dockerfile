# Black-box test consumer (tests/compose.test.yml). No SUT sources or internal imports: only the wire.
# Two targets: `android` (profile android-emu: the consumer plus the emulator's libraries and Appium) and `consumer`,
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

# Bun installs Appium; Node runs it (Appium 4 needs Node 24; Debian 13 has 20). The Debian Bun image, not the Alpine one:
# sharp comes built for the C library of the image that installs it.
FROM node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7 AS node
FROM oven/bun:1.4.5-slim@sha256:b780593f3e10918cbdaec3d5a08d52224b9198069a65eb47812085c2ec007643 AS appium
WORKDIR /appium
COPY android/appium/package.json android/appium/bun.lock ./
# Hoisted: run-in-container.sh links the top level of node_modules into Appium's home.
RUN bun install --frozen-lockfile --linker hoisted

# The emulator, adb and the system images are the host's Android SDK, mounted read-only; only their libraries are here.
# Java: Appium signs its helper APK with the SDK's apksigner.
FROM base AS android
RUN apt-get update && apt-get install -y --no-install-recommends openjdk-21-jre-headless openssl \
      libx11-6 libxcb1 libgl1 libpulse0 libnss3 libxkbfile1 libdbus-1-3 \
    && rm -rf /var/lib/apt/lists/*
# Appium looks its user up by name, so the uid the service runs with (the caller's, for the results folder) gets one.
ARG RUN_UID=1000
RUN useradd --uid "$RUN_UID" --no-create-home phone
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=appium /appium /appium
COPY android/requirements.txt ./requirements-android.txt
RUN pip install --verbose -r requirements-android.txt
COPY android ./android
RUN chmod -R a+rX /app /appium
ENTRYPOINT ["bash", "/app/android/run-in-container.sh"]

FROM base AS consumer
USER 10004:10004
CMD ["pytest", "-v", "--tb=short", "-p", "e2e_report"]
