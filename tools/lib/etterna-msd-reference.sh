#!/usr/bin/env bash
# Native oracle: compares calculation only, not Etterna's original SM/SSC parser.
set -euo pipefail
if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo 'Usage: tools/lib/etterna-msd-reference.sh MSD_ROWS.tsv [ETTERNA_SOURCE_ROOT]' >&2
    exit 2
fi
rows=$1
root=${2:-references/etterna}
mina="$root/src/Etterna/MinaCalc"
[[ -f "$mina/MinaCalc.cpp" && -f "$rows" ]] || { echo 'Missing Etterna source or MSD rows TSV' >&2; exit 2; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# In the supplied v527 Etterna tree this one disk-loader call is unguarded even
# with STANDALONE_CALC; it is not available in a standalone build. Remove it in
# a temporary translation unit only; no actual game source is modified.
sed 's/ulbu_in_charge->load_calc_params_from_disk(true);/\/\* disk loader disabled in standalone oracle \*\//' "$mina/MinaCalc.cpp" > "$tmp/MinaCalc.cpp"
cat > "$tmp/probe.cpp" <<'CPP'
#include "MinaCalc.h"
#include <iostream>
#include <iomanip>
#include <vector>
int main() {
    std::vector<NoteInfo> rows;
    unsigned mask; float t;
    while (std::cin >> mask >> t) rows.push_back({mask,t});
    if (GetCalcVersion()!=527) { std::cerr << "Expected MinaCalc v527\n"; return 2; }
    Calc calc;
    auto out=MinaSDCalc(rows,4,&calc);
    if (out.size()!=14) return 3;
    std::cout << "rate\tOverall\tStream\tJumpstream\tHandstream\tStamina\tJackSpeed\tChordjack\tTechnical\n";
    std::cout << std::fixed << std::setprecision(8);
    for (size_t i=0;i<out.size();++i) {
        if(out[i].size()!=8) return 3;
        std::cout << (i+7)/10.0;
        for(float v:out[i]) std::cout << '\t' << v;
        std::cout << '\n';
    }
}
CPP
"${CXX:-g++}" -std=c++20 -O2 -DNDEBUG -DSTANDALONE_CALC -I "$mina" "$tmp/probe.cpp" "$tmp/MinaCalc.cpp" -o "$tmp/probe"
awk -F '\t' 'NR==1 {if ($1!="row" || $2!="mask" || $3!="seconds") exit 2;next} {if(NF!=3)exit 2;print $2,$3}' "$rows" > "$tmp/rows"
"$tmp/probe" < "$tmp/rows"
