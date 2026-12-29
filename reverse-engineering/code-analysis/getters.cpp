// Counts calls whose argument was just loaded from [entity+0x9c], grouped by callee.
#include <cstdio>
#include <cstdint>
#include <vector>
#include <map>
#include <algorithm>
using namespace std;int main(){FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);map<uint64_t,int> m;int loads=0;for(size_t i=1;i+40<t.size();i++){if(t[i]!=0x8b||(t[i+1]&0xf8)!=0x88||*(uint32_t*)&t[i+2]!=0x9c)continue;loads++;for(size_t k=i+6;k<i+26;k++)if(t[k]==0xe8){uint64_t q=0x140001000+k+5+*(int32_t*)&t[k+1];if(q>=0x140001000&&q<0x145f41000){m[q]++;break;}}}
vector<pair<int,uint64_t>> v;for(auto&x:m)v.push_back({x.second,x.first});sort(v.rbegin(),v.rend());int big=0;for(auto&x:v)if(x.first>=5)big++;printf("id loads %d, callees %zu, used 5+ times %d\n",loads,v.size(),big);for(size_t i=0;i<v.size()&&i<60;i++)printf("%llx:%d ",(unsigned long long)v[i].second,v[i].first);puts("");}
