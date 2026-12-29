// mid <hashes> <small words> <big words> : <prefix><middle>component with a middle of one big word, or up to two small words (three from the top 400)
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <cstdlib>
#include <string>
#include <vector>
#include <unordered_map>
using namespace std;typedef uint32_t u;static u A(u h,const string&s){for(uint8_t c:s){h+=c;h+=h<<10;h^=h>>6;}return h;}static u F(u h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}static vector<string> rd(const char*n){vector<string> r;char b[200];FILE*f=fopen(n,"r");while(fgets(b,200,f)){b[strcspn(b," \t\n")]=0;r.push_back(b);}fclose(f);return r;}
int main(int c,char**v){unordered_map<u,int> H;static uint8_t bf[1<<16];for(auto&s:rd(v[1])){u h=strtoul(s.c_str(),0,16);H[h]=0;bf[h>>16]=1;}auto S=rd(v[2]),B=rd(v[3]);double n=0;auto T=[&](u h,int k,const string&s){n++;u x=F(h);if(bf[x>>16]&&H.count(x))printf("%08x\t%d\t%s\n",x,k,s.c_str());};
for(string suf:{"component","comp",""})for(string p:{"cped","cvehicle","cobject","cpickup","centity","c","fw","cprojectile","cprop","canimal","cdynamicentity","cphysical","cveh","cobj","fwentity","cbike","cboat","cheli","cautomobile","ctrain","cplayer"}){if(suf==""&&p=="c")continue;u h=A(0,p);T(A(h,suf),0,p+"||"+suf);for(auto&w:B)T(A(A(h,w),suf),1,p+"|"+w+"|"+suf);if(suf=="")continue;for(size_t i=0;i<S.size();i++){u a=A(h,S[i]);for(size_t j=0;j<S.size();j++){u b=A(a,S[j]);T(A(b,suf),2,p+"|"+S[i]+S[j]+"|"+suf);}}}
fprintf(stderr,"tries %.0fM, by chance %.1f\n",n/1e6,n*H.size()/4294967296.);}
