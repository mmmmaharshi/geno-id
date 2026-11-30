# Local runners: dieharder / TestU01 / PractRand on this Windows box (#64)

Question (#64): which runners work local-only on this Windows box - binaries, WSL needs, time costs, what to rule out?

## Box (verified this session)

- Windows, PowerShell. Python 3.14.7, gcc (MSYS2 UCRT64) 16.2.0, Bun 1.4.4, Node v26.13.1.
- WSL2: Ubuntu-24.04 (Stopped; starts on demand), 4 cores, ~3 GB RAM.
- Repo: src/scripts/nist-bridge.py (full 15-test NIST battery, nightly/weekly-gated), requirements.txt pins nist80022==0.2.0 numpy==2.5.2 scipy==1.18.1.

## Findings

- NIST bridge: YES native Windows now. numpy 2.5.2 / scipy 1.18.1 / nist80022 0.2.0 installed and match pins (verified via pip show). No WSL needed.
- dieharder: YES via WSL now. /usr/bin/dieharder 3.31.1 already installed in Ubuntu-24.04 (verified via dpkg -l). No native Windows binary on PATH.
- TestU01: YES via WSL after one apt install. NOT installed (no headers, no utils). apt-cache shows testu01-bin + libtestu01-0-dev available. Needs sudo apt install plus a small C harness.
- PractRand: YES after source build (WSL or MSYS2 gcc). Nowhere on box (no binary, no apt package - expected: ships as source zip, current PractRand_0.96.zip on SourceForge). Unzip + make, pipe bits into RNG_test stdin.

## Time costs (primary sources; old-hardware baselines)

- TestU01: SmallCrush ~2 min, Crush ~1.7 h, BigCrush ~4 h on 1.7 GHz P4 simple RNG; 2x+ for complex RNGs (Wikipedia TestU01, citing L Ecuyer/Simard guide). Treat SmallCrush as minutes, Crush overnight, BigCrush weekly.
- dieharder: full dieharder -a is hours-scale (Duke docs; rurban fork notes). Run one test first (seconds), full suite nightly/weekly.
- PractRand: streams with no upper limit; standard gates 1 GB quick to 32 GB deep (tools.txt). Deep runs are hours, throughput-bound - weekly.
- NIST bridge: full 15-test already marked nightly/weekly-only in its docstring; PRs gate on stats.ts --quick.

## Rule out

- Native Windows dieharder/TestU01 binaries: ruled out. Upstream is POSIX-only; nothing on PATH. rurban/dieharder has Windows nightlies but unverified here - do not depend on it; WSL apt copy is verified.
- apt/pip install practrand: ruled out. No such package; it is a SourceForge source zip + make.
- Cygwin path: ruled out. Nothing installed; WSL2 Ubuntu already covers POSIX need with less setup.
- Per-push BigCrush / dieharder -a / deep PractRand: ruled out. Hours-scale suites belong on nightly/weekly + workflow_dispatch, same as NIST bridge already does.
- MSVC build of PractRand as first path: ruled out. MSYS2 gcc 16.2 is on PATH and matches the make-based build.

## Suggested local order

1. NIST bridge native now (zero setup). 2. dieharder via WSL now (zero setup). 3. sudo apt install testu01-bin libtestu01-0-dev, then SmallCrush (minutes). 4. Build PractRand 0.96 from source, then 1 GB gate. 5. Crush/BigCrush/deep PractRand as weekly jobs.

## Sources

- Duke dieharder distribution (R. G. Brown): https://webhome.phy.duke.edu/~rgb/General/dieharder.php
- rurban/dieharder releases (Windows nightlies noted, unverified): https://github.com/rurban/dieharder/releases
- TestU01 user guide compact (L Ecuyer/Simard): https://simul.iro.umontreal.ca/testu01/guideshorttestu01.pdf
- TestU01 battery times: https://en.wikipedia.org/wiki/TestU01
- PractRand files (0.96 source zip): https://sourceforge.net/projects/pracrand/files/
- PractRand docs/tools (RNG_test stdin piping): https://pracrand.sourceforge.net/tools.txt
- This box: wsl --list, dpkg -l, apt-cache search testu01, pip show nist80022, requirements.txt, src/scripts/nist-bridge.py docstring.
