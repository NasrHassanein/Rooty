@echo off
rem Windows stand-in for a build that hangs at start (R30 tests).
ping -n 3601 127.0.0.1 >nul
