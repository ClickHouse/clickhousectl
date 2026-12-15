#!/usr/bin/env bash
# Fail when a Windows PE executable loads a DLL from the Visual C++
# redistributable, which a clean Windows host does not have. Release binaries
# link the C runtime statically (`.cargo/config.toml`), so they must not.
#
# Usage: check-pe-imports.sh <file.exe>
#
# Reads the import and delay-import tables with coreutils only, so it runs in
# Git Bash on every Windows runner without dumpbin or Python. Prints each
# imported DLL. Exits 1 on a forbidden import and 2 when the file is not a PE
# image it can read or lists no imports at all.
set -euo pipefail

[[ $# -eq 1 ]] || { echo "usage: $0 <file.exe>" >&2; exit 2; }
file=$1
[[ -f "$file" ]] || { echo "not a file: $file" >&2; exit 2; }
size=$(wc -c < "$file")

fail() { echo "$file: $1" >&2; exit 2; }

# read_uints <offset> <width> <count>: unsigned little-endian integers.
read_uints() {
    (( $1 >= 0 && $1 + $2 * $3 <= size )) || fail "truncated PE image"
    od -An -v -t "u$2" -j "$1" -N "$(( $2 * $3 ))" -- "$file"
}
read_uint() { read_uints "$1" "$2" 1 | tr -d '[:space:]'; }

[[ $(head -c 2 -- "$file") == MZ ]] || fail "missing MZ header"
pe=$(read_uint 60 4)
[[ $(read_uint "$pe" 4) == 17744 ]] || fail "missing PE signature"   # "PE\0\0"
sections=$(read_uint $(( pe + 6 )) 2)
optional_size=$(read_uint $(( pe + 20 )) 2)
optional=$(( pe + 24 ))
case $(read_uint "$optional" 2) in
    267) directories=$(( optional + 96 )) ;;   # PE32
    523) directories=$(( optional + 112 )) ;;  # PE32+
    *) fail "unknown optional header" ;;
esac
directory_count=$(read_uint $(( directories - 4 )) 4)

# Section headers: VirtualSize, VirtualAddress, SizeOfRawData, PointerToRawData.
raw_table=$(read_uints $(( optional + optional_size )) 4 $(( sections * 10 )))
read -r -a table <<< "${raw_table//$'\n'/ }"

offset_of() {
    local rva=$1 i base raw_size
    for (( i = 0; i < sections; i++ )); do
        base=${table[i * 10 + 3]}
        raw_size=${table[i * 10 + 4]}
        if (( raw_size > 0 && rva >= base && rva - base < raw_size )); then
            echo $(( rva - base + table[i * 10 + 5] ))
            return
        fi
    done
    fail "RVA $rva is outside every section"
}

dll_name() {
    local name offset
    offset=$(offset_of "$1")
    IFS= read -r -d '' name < <(dd if="$file" bs=1 skip="$offset" count=256 2>/dev/null) || true
    [[ -n $name ]] || fail "empty import name"
    printf '%s\n' "$name"
}

imports=()
# list_dlls <directory index> <descriptor size> <name field index>
list_dlls() {
    local index=$1 width=$2 field=$3 rva at raw fields
    (( index < directory_count )) || return 0
    rva=$(read_uint $(( directories + index * 8 )) 4)
    (( rva != 0 )) || return 0
    at=$(offset_of "$rva")
    while :; do
        raw=$(read_uints "$at" 4 $(( width / 4 )))
        read -r -a fields <<< "${raw//$'\n'/ }"
        (( fields[field] != 0 )) || return 0
        imports+=("$(dll_name "${fields[field]}")")
        at=$(( at + width ))
    done
}
list_dlls 1 20 3    # IMAGE_IMPORT_DESCRIPTOR.Name
list_dlls 13 32 1   # IMAGE_DELAYLOAD_DESCRIPTOR.DllNameRVA

(( ${#imports[@]} > 0 )) || fail "no imported DLLs found"
forbidden=0
for dll in "${imports[@]}"; do
    printf '%s\n' "$dll"
    case ${dll,,} in
        vcruntime*.dll | msvcp*.dll | concrt*.dll | vcomp*.dll | vccorlib*.dll | ucrtbased.dll | msvcr[0-9]*.dll)
            echo "::error::$file imports $dll from the Visual C++ redistributable" >&2
            forbidden=1
            ;;
    esac
done
exit "$forbidden"
