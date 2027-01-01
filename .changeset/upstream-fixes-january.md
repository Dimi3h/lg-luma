---
'lg-luma': minor
---

Home recovers by itself when it was slow to return once: after one failed return Luma started afresh on every Home press until the next cold boot, which a TV on standby may not see for weeks. It now tries again after 5 minutes, then after 30, and only stays on the slow path after three failures in a row.

Fixes and speedups taken over from upstream Luma 3.29.0: linked shader programs are kept between launches so Luma starts faster; Luna connections are reused per worker instead of opened per call; Magic Remote pointer and OK presses no longer consume each other and short cursor gaps no longer drop a click (holding the pointer button now takes 1.1 s, OK still 0.6 s); a restored or still moving pointer no longer takes the focus when Home returns; files staged for Home and the screensaver stay readable after an in-app update, and ones left unreadable are repaired.
