@echo off
rem bin\mingclip.cmd - runs agent\cli.ts on Windows. Put the bin folder on PATH.
node --no-warnings "%~dp0..\agent\cli.ts" %*
