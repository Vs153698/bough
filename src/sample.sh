# Sample only on demand. Use the same working set definition as nerdctl.
set -euo pipefail
names=$(sudo -n nerdctl ps -a --no-trunc --format '{{.ID}} {{.Names}} {{.Status}}')
[[ -n $names ]] || exit 0
declare -A before
while read -r id name status; do
    [[ $status == Up* || $status == *Paused* || $status == Running* ]] || continue
    [[ $id =~ ^[0-9a-f]{64}$ ]] || exit 1
    dir=/sys/fs/cgroup/system.slice/nerdctl-$id.scope
    read -r key usec <"$dir/cpu.stat"
    [[ $key == usage_usec ]] || exit 1
    before[$id]=$usec
done <<<"$names"
read -r start _ </proc/uptime
sleep 0.2
read -r end _ </proc/uptime
while read -r id name status; do
    [[ $status == Up* || $status == *Paused* || $status == Running* ]] || continue
    dir=/sys/fs/cgroup/system.slice/nerdctl-$id.scope
    read -r key usec <"$dir/cpu.stat"
    read -r bytes <"$dir/memory.current"
    read -r frozen <"$dir/cgroup.freeze"
    inactive=
    while read -r k v; do
        if [[ $k == inactive_file ]]; then inactive=$v; break; fi
    done <"$dir/memory.stat"
    [[ -n $inactive && $key == usage_usec ]] || exit 1
    echo "$name $((usec - before[$id])) $((bytes > inactive ? bytes - inactive : bytes)) $frozen"
done <<<"$names" | awk -v t="$start" -v end="$end" 'BEGIN {if(end<=t)exit 1} {printf "%s %.4f%% %.0fB %s\n",$1,$2/((end-t)*10000),$3,$4}'
