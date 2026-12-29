// callers <addr...> : functions that call each address, with how many of the given addresses each one calls
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <vector>
#include <map>
#include <set>
#include <algorithm>
using namespace std;typedef uint64_t U;int main(int c,char**v){FILE*f=fopen("g.exe","rb");vector<uint8_t>t(0x5f3f966),p(0x36cbac);fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x6e03a00,0);fread(p.data(),1,p.size(),f);set<U> A;for(int i=1;i<c;i++)A.insert(strtoull(v[i],0,16));vector<pair<U,U>> R;for(size_t k=0;k+12<=p.size();k+=12){U a=*(uint32_t*)&p[k],e=*(uint32_t*)&p[k+4];if(a)R.push_back({0x140000000+a,0x140000000+e});}sort(R.begin(),R.end());map<U,map<U,int>> m;for(size_t i=0;i+5<t.size();i++)if(t[i]==0xe8||t[i]==0xe9){U q=0x140001000+i+5+*(int32_t*)&t[i+1];if(!A.count(q))continue;U at=0x140001000+i;auto it=upper_bound(R.begin(),R.end(),make_pair(at,~0ull));if(it==R.begin())continue;--it;if(at<it->second)m[it->first][q]++;}
vector<tuple<int,int,U>> o;for(auto&x:m){int n=0;for(auto&y:x.second)n+=y.second;o.push_back({x.second.size(),n,x.first});}sort(o.rbegin(),o.rend());printf("functions %zu\n",o.size());for(size_t i=0;i<o.size()&&i<25;i++){U a=get<2>(o[i]);auto it=lower_bound(R.begin(),R.end(),make_pair(a,(U)0));printf("%llx size %llx kinds %d calls %d\n",a,it->second-a,get<0>(o[i]),get<1>(o[i]));}}
