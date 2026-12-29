#!/bin/zsh
# spawncar.sh: once the player exists, spawns a car with the VISE menu's spawner and gets in, until wander.luau reports a car.
cd /Users/you/Downloads/gta6-ports/binja/run
for i in {1..60}; do grep -q 'fly: PLAYER' vise/vise.log 2>/dev/null && break; sleep 4; done; sleep 12
for i in {1..6}; do
  grep -q 'drive: in a car' vise/vise.log && break
  ./menu.sh run veh_cat_sports/bravado_banshee; sleep 8
  grep -q 'drive: in a car' vise/vise.log && break
  ./menu.sh run vehicle/warp_into_nearest_vehicle; sleep 6
done
./shot car-stale >/dev/null; ./shot car; grep -E 'drive:|tour:|spawn' vise/vise.log | tail -8 | cut -c1-180
