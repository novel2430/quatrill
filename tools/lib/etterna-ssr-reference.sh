#!/usr/bin/env bash
# Generate the native reference output for the same synthetic rows as the Rust test.
# Use the supplied Etterna v527 checkout. No changes to that checkout.
set -euo pipefail
root=${1:-references/etterna}
mode=${2:-ssr}
mina="$root/src/Etterna/MinaCalc"
[[ -f "$mina/MinaCalc.cpp" ]] || { echo 'Missing Etterna source' >&2; exit 2; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if [[ "$mode" == ssr ]]; then
    sed 's/ulbu_in_charge->load_calc_params_from_disk(true);/\/\* disk loader disabled in standalone oracle \*\//' "$mina/MinaCalc.cpp" > "$tmp/MinaCalc.cpp"
    cat > "$tmp/probe.cpp" <<'CPP'
#include "MinaCalc.h"
#include <iostream>
#include <iomanip>
#include <vector>
int main(){
 if(GetCalcVersion()!=527)return 2;
 std::vector<NoteInfo> rows;unsigned masks[]={1,2,4,8,3,4,1,10};
 for(int i=0;i<256;++i)rows.push_back({masks[i%8],i*0.125f});
 Calc calc;std::cout<<std::fixed<<std::setprecision(8)<<"rate\tgoal\tOverall\tStream\tJumpstream\tHandstream\tStamina\tJackSpeed\tChordjack\tTechnical\n";
 for(float rate:{0.8f,1.0f,1.2f,1.5f})for(float goal:{0.75f,0.89f,0.93f,0.965f,0.99f}){
  auto out=MinaSDCalc(rows,rate,goal,4,&calc);if(out.size()!=8)return 3;
  std::cout<<rate<<'\t'<<goal;for(float v:out)std::cout<<'\t'<<v;std::cout<<'\n';
 }
}
CPP
    "${CXX:-g++}" -std=c++20 -O2 -DNDEBUG -DSTANDALONE_CALC -I "$mina" "$tmp/probe.cpp" "$tmp/MinaCalc.cpp" -o "$tmp/probe"
    "$tmp/probe"
elif [[ "$mode" == aggregate ]]; then
    cat > "$tmp/probe.cpp" <<'CPP'
#include <cmath>
#include "MinaCalcHelpers.h"
#include <iomanip>
#include <iostream>
int main(){
 std::cout<<std::setprecision(9);unsigned n;
 while(std::cin>>n){std::vector<float> vals(n);for(float &v:vals)std::cin>>v;
 float out=std::clamp(aggregate_skill(vals,0.1L,1.05F,0.0F,10.24F),0.F,100.F);
 std::cout<<out;for(float v:vals)std::cout<<'\t'<<v;std::cout<<'\n';}
}
CPP
    "${CXX:-g++}" -std=c++20 -O2 -I "$mina" "$tmp/probe.cpp" -o "$tmp/probe"
    # First field is the expected output, remaining fields are input SSRs.
    awk -F '\t' '{printf "%d",NF-1;for(i=2;i<=NF;i++)printf " %s",$i;printf "\n"}' crates/app/tests/fixtures/etterna-aggregate-v527.tsv | "$tmp/probe"
else
    echo 'Usage: tools/lib/etterna-ssr-reference.sh [ETTERNA_SOURCE_ROOT] [ssr|aggregate]' >&2; exit 2
fi
