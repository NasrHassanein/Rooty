#!/bin/sh
# Stand-in for a build that hangs before the success point: the 60 s start watchdog must
# count it as a failed start (FR-028a, research R30). Tests shorten the watchdog.
exec sleep 3600
