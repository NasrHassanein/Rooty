# Rooty metrics probe v1 (contracts/metrics-probe.md). Read-only: no writes, no temp files.
# Needs only sh, uname, awk, sleep, df and /proc. Fed to `sh -s` on stdin.
LC_ALL=C
export LC_ALL
echo rooty_probe=1
os=$(uname -s)
echo "os=$os"
if [ "$os" != Linux ]; then
  echo unsupported=1
  exit 0
fi
# CPU: two /proc/stat samples one second apart. iowait counts as idle; guest time is already
# part of user time, so only the first eight counters are summed.
cpu_sample() {
  awk '/^cpu /{t=0; for(i=2;i<=9&&i<=NF;i++) t+=$i; print $5+$6, t; exit}' /proc/stat
}
set -- $(cpu_sample)
i1=$1
t1=$2
sleep 1
set -- $(cpu_sample)
i2=$1
t2=$2
awk -v i1="$i1" -v t1="$t1" -v i2="$i2" -v t2="$t2" \
  'BEGIN{dt=t2-t1; di=i2-i1; if (dt>0) printf "cpu_pct=%.1f\n", (dt-di)*100/dt}'
awk '/^MemTotal:/{t=$2} /^MemAvailable:/{a=$2} END{if (t>0 && a!="") printf "mem_pct=%.1f\n", (1-a/t)*100}' /proc/meminfo
df -P / | awk 'NR==2{gsub("%","",$5); print "disk_root_pct=" $5}'
awk '{print "load_1m=" $1}' /proc/loadavg
awk '{printf "uptime_secs=%d\n", $1}' /proc/uptime
