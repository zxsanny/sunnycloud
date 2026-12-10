---
title: On zxstation the default java is JDK 26 and breaks the Android release build; use the JDK 21 beside it
applies_when: running flutter, gradlew, scripts/ci/mobile-*.sh or tests/run.sh --profile android-emu on zxstation
source: 2026-12-10, loop 1, AZ-4003 (compileReleaseJavaWithJavac: "jlink build ... cannot find the build signature")
---

`java` on the PATH is `~/.local/share/packbin-jdk26`, which another project updates in place. Gradle keeps a JDK image
made by `jlink` in its cache, and after such an update the build fails in `compileReleaseJavaWithJavac`.

```bash
export ANDROID_HOME=~/Android/sdk JAVA_HOME=~/.local/share/jdk21-temurin/jdk PATH=~/.local/share/jdk21-temurin/jdk/bin:$PATH
```
