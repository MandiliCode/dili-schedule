#!/usr/bin/env bash
# Renders the app's main screens to PNG files (Linux, needs xvfb-run).
# Used by CI and for the README. Usage: scripts/screenshots.sh [output-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/screenshots-local}"
BIN="$ROOT/target/debug/dili-schedule"
mkdir -p "$OUT"

cargo build -p dili-schedule --features dev-screenshot --manifest-path "$ROOT/Cargo.toml"

# shot <name> <language> <theme> <sample|empty|first> <"Day HH:MM"> [extra args]
shot() {
    local name=$1 lang=$2 theme=$3 mode=$4 now=$5
    shift 5
    local data
    data="$(mktemp -d)"
    local onboarded=true
    [ "$mode" = first ] && onboarded=false
    printf 'version = 1\nlanguage = "%s"\ntheme = "%s"\nonboarded = %s\n' "$lang" "$theme" "$onboarded" > "$data/settings.toml"
    [ "$mode" = sample ] && cp "$ROOT/app/assets/sample-schedule.toml" "$data/schedule.toml"
    SLINT_BACKEND=winit-software xvfb-run -a -s "-screen 0 1400x1000x24" \
        "$BIN" --data-dir "$data" --now "$now" --screenshot "$OUT/$name.png" "$@" 2>&1 | grep -v "xdg desktop" || true
    rm -rf "$data"
    [ -f "$OUT/$name.png" ] || { echo "screenshot $name failed" >&2; exit 1; }
    echo "saved $OUT/$name.png"
}

shot main-light      en light sample "Tue 11:20"
shot main-dark       en dark  sample "Sun 13:10"
shot main-arabic     ar dark  sample "Mon 10:40"
shot main-indonesian id light sample "Wed 16:30"
shot welcome         en light first  "Sun 09:00" --welcome-step 0
shot welcome-who-ar  ar light first  "Sun 09:00" --welcome-step 1
shot welcome-theme   en dark  first  "Sun 09:00" --welcome-step 2
shot welcome-week-ar ar light first  "Sun 09:00" --welcome-step 3
shot settings        en dark  sample "Tue 11:20" --settings
shot settings-ar     ar light sample "Tue 11:20" --settings
shot popup           en light sample "Tue 11:20" --open-course 0
shot popup-ar        ar dark  sample "Mon 10:40" --open-course 2
shot editor          en light sample "Tue 11:20" --edit-course 0
shot editor-arabic   ar dark  sample "Tue 11:20" --edit-course 2
shot new-course      en light sample "Tue 11:20" --new-course
shot undo-toast      en light sample "Tue 11:20" --delete-course 0
shot undo-toast-dark en dark  sample "Tue 11:20" --delete-course 0
shot hold-to-move    en light sample "Tue 11:20" --demo-hold 9
shot done-for-today  en light sample "Sun 15:00"
shot day-off-arabic  ar dark  sample "Fri 11:00"
shot empty           en light empty  "Tue 11:20"
shot day-light       en light sample "Tue 11:20" --day-view
shot calendar        en light sample "Tue 11:20" --calendar
shot calendar-arabic ar dark  sample "Tue 11:20" --calendar
shot new-event       en light sample "Tue 11:20" --calendar --new-event
shot next-week       en light sample "Tue 11:20" --week 1
shot semester        ar light sample "Tue 11:20" --semester
shot plans           en light sample "Tue 11:20" --extras
shot plans-arabic    ar dark  sample "Tue 11:20" --extras
shot new-plan        en light sample "Tue 11:20" --extras --new-plan
shot edit-plan-ar    ar dark  sample "Tue 11:20" --extras --edit-plan 1
shot checklist       en light sample "Tue 11:20" --extras --checklist
shot checklist-ar    ar dark  sample "Tue 11:20" --extras --checklist
shot attendance      en light sample "Tue 11:20" --attendance
shot attendance-ar   ar dark  sample "Tue 11:20" --attendance
shot join            en light sample "Thu 08:52" --extras
shot join-arabic     ar light sample "Thu 08:52" --extras
shot online-card     en light sample "Tue 11:20" --extras --open-course 1
shot online-editor   ar dark  sample "Tue 11:20" --extras --edit-course 1
shot plans-day       en light sample "Thu 11:20" --extras --day-view
shot plans-calendar  ar light sample "Tue 11:20" --extras --calendar
shot day-dark        en dark  sample "Tue 11:20" --day-view
shot day-arabic      ar light sample "Mon 10:40" --day-view
shot hidden-course   en light sample "Tue 11:20" --hide-course 6
shot hidden-arabic   ar dark  sample "Tue 11:20" --hide-course 6
shot hide-dialog     en light sample "Tue 11:20" --hide-dialog 6
shot narrow          en light sample "Tue 11:20" --size 940x720
shot compact-arabic  ar dark  sample "Tue 11:20" --size 820x700
shot class-moment    en light sample "Tue 11:20" --moment start
shot last-class-ar   ar dark  sample "Tue 11:20" --moment last
shot unsaved-changes en light sample "Tue 11:20" --edit-course 0 --confirm unsaved
shot theme-oled      en dark  sample "Tue 11:20" --theme oled
shot theme-hc-light  en light sample "Tue 11:20" --theme hc-light
shot theme-retro     en dark  sample "Tue 11:20" --theme retro-dark
shot theme-retro-ar  ar light sample "Mon 10:40" --theme retro-light
shot theme-editor    en light sample "Tue 11:20" --theme-editor
