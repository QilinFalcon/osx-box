#!/usr/bin/env python3
"""views.py <translated library>: the views a translated program asks the heap for, read from its code.
One line each: the word of the draw that holds the table, the place in the table, what it is, how it is used."""
import re, subprocess, sys, collections

text = subprocess.run(["xcrun", "metal-objdump", "--disassemble", sys.argv[1]], capture_output=True, text=True).stdout
lines = [l for l in text.split("\n") if l.startswith("  ")]
made, users = {}, collections.defaultdict(list)
for l in lines:
    m = re.match(r"  (%\d+) = (.*)", l)
    body = m.group(2) if m else l
    if m: made[m.group(1)] = body
    for name in set(re.findall(r"%\d+", body)): users[name].append((m.group(1) if m else None, body))

def follow(start, through=("lshr", "icmp", "select", "mul", "zext", "getelementptr", "bitcast", "shl", "add", "and")):
    """Every load and call reached from a value by plain steps."""
    seen, queue, ends = {start}, [start], []
    while queue:
        for name, body in users[queue.pop()]:
            op = body.split()[0]
            if op in ("load", "call", "store"): ends.append((name, body))
            elif name and op in through and name not in seen and not (op == "add" and re.search(r", \d+$", body) and body.split()[1] == "i32" and name in places):
                seen.add(name); queue.append(name)
    return ends

tables = {}
for name, body in made.items():
    m = re.match(r"getelementptr inbounds i32, i32 addrspace\(2\)\* %\d+, i64 (\d+)$", body)
    if m:
        for user, used in users[name]:
            if used.startswith("load i32"): tables[user] = int(m.group(1))
places = {}
for name, body in made.items():
    m = re.match(r"add i32 (%\d+), (\d+)$", body)
    if m and m.group(1) in tables: places[name] = (tables[m.group(1)], int(m.group(2)))
found = collections.defaultdict(set)
def look(start, key):
    for name, body in follow(start):
        m = re.match(r"load %struct\._(\w+)_t addrspace\(1\)\*", body)
        if m:
            how = {re.search(r"@air\.(\w+?)_texture", used).group(1) for _, used in users[name] if "@air." in used and "_texture" in used}
            found[key].add(m.group(1) + " " + "+".join(sorted(how)))
        elif body.startswith("load i8 addrspace(1)*"):
            writes = any(b.startswith("store") for _, b in follow(name))
            found[key].add("bytes written" if writes else "bytes")
for name, key in places.items(): look(name, key)
for name, word in tables.items(): look(name, (word, 0))
for (word, place), kinds in sorted(found.items()):
    furthest = ""
    print(f"word {word} +0x{place:03x}  {', '.join(sorted(kinds))}")
print("words of the draw read:", sorted(set(int(m.group(1)) for b in made.values() for m in [re.match(r"getelementptr inbounds i32, i32 addrspace\(2\)\* %\d+, i64 (\d+)$", b)] if m)))
print("threads:", re.findall(r'air.compute|air.fragment', text)[:1], "samplers at:", sorted(set(int(x) // 24 for b in made.values() for x in re.findall(r"load %struct\._sampler_t", b) and [0])))
