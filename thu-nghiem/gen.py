import os,re,sys,random,hashlib
from lxml import etree as E
XSL='{http://www.w3.org/1999/XSL/Transform}'
SRC='/home/claude/src_itax/iTax Viewer/data'
L='/home/claude/work/low'
IH='http://www.nhantokhai.gdt.gov.vn/xslt'
def lower():
    for r,_,fs in os.walk(SRC+'/xslt'):
        for f in fs:
            if f.lower().endswith(('.xsl','.xslt')):
                p=os.path.join(r,f); q=os.path.join(L,'data',os.path.relpath(p,SRC).lower())
                os.makedirs(os.path.dirname(q),exist_ok=True)
                b=open(p,'rb').read()
                try: t=E.fromstring(b,E.XMLParser(remove_comments=True))
                except Exception: continue
                for s in t.iter('{urn:schemas-microsoft-com:xslt}script'): s.getparent().remove(s); break
                for i in t.iter(XSL+'include'): i.set('href',i.get('href').replace('\\','/').lower())
                for i in t.iter(XSL+'stylesheet'):
                    i.set('version','1.0')
                E.ElementTree(t).write(q,encoding='utf-8')
if not os.path.isdir(L): lower()
cache={}
def load(p):
    if p not in cache: cache[p]=E.parse(p).getroot()
    return cache[p]
def templates(p,acc=None,seen=None):
    acc={} if acc is None else acc; seen=set() if seen is None else seen
    p=os.path.normpath(p)
    if p in seen or not os.path.exists(p): return acc
    seen.add(p)
    for c in load(p):
        if c.tag==XSL+'include': templates(os.path.join(os.path.dirname(p),c.get('href')),acc,seen)
        elif c.tag in(XSL+'variable',XSL+'param'): acc.setdefault('#g',[]).append(c)
        elif c.tag==XSL+'template':
            if c.get('name'): acc[c.get('name')]=c
            if c.get('match')=='/': acc['/']=c
    return acc
class N:
    def __init__(s,name): s.name=name;s.ch=[];s.val=None
    def get(s,n):
        for c in s.ch:
            if c.name==n: return c
        c=N(n); s.ch.append(c); return c
STEP=r"(?:[A-Za-z_][\w.-]*|\*\[local-name\(\)='[\w.-]+'\])"
PATH=re.compile(r"(?<![\w$@'.:-])(/?"+STEP+r"(?:/"+STEP+r")*)(?![\w(:-])")
def steps(p): return [re.sub(r"\*\[local-name\(\)='([\w.-]+)'\]",r'\1',x) for x in re.findall(STEP,p)]
KW={'and','or','div','mod','not','position','last','true','false'}
def val(rnd,name,e):
    if 'stringDatetime' in e: return rnd.choice(['2024-03-15','05/12/2023','2024-01-02T10:20:30'])
    if 'formatNumber' in e: return rnd.choice(['1234567','-45000','0','1500.75','123'])
    if 'format-number' in e: return rnd.choice(['1234567.5','0','999'])
    if name=='kieuKy': return rnd.choice('MQYD')
    if name in('kyKKhai',): return '03/2024'
    if 'kyTinhThue' in e: return '01/03/2024'
    if name.startswith('ngay'): return '2024-03-15'
    return None
def gen(p,rnd):
    T=templates(p); root=N('#')
    count=[0]
    def expr(ctx,e,vs,lit=None):
        out=[]
        e2=re.sub(r"'[^']*'",lambda m:m[0] if 'local-name' in e else "''",e)
        for m in re.finditer(r'\$([\w.-]+)((?:/'+STEP+r')*)(?!\()',e2):
            n=vs.get(m[1])
            if n is None: continue
            for st in steps(m[2]): n=n.get(st)
            if n.val is None: n.val=val(rnd,n.name,e)
            q=re.match(r"\s*=\s*'([^']+)'",e[m.end():]) if e2==e else re.search(re.escape(m[0])+r"\s*=\s*'([^']+)'",e)
            if q and rnd.random()<.6: n.val=q[1]
            out.append(n)
        for m in PATH.finditer(e2):
            pth=m[1]; st=steps(pth)
            if not st or (len(st)==1 and st[0] in KW): continue
            pre=e2[:m.start()]
            base=ctx
            if pth[0]=='/': base=root if not pre.endswith(')') else ctx
            mv=re.search(r'\$([\w.-]+)$',pre)
            if mv: base=vs.get(mv[1],ctx) if pth[0]=='/' else ctx
            n=base
            for s in st: n=n.get(s)
            if n.val is None: n.val=val(rnd,n.name,e)
            m2=re.match(r"\s*(?:!?=)\s*'([^']+)'",e[m.end():]) if e2==e or True else None
            out.append(n)
        for a,b in re.findall(r"("+STEP+r"(?:/"+STEP+r")*)\s*=\s*'([^']+)'",e):
            st=steps(a)
            if a.startswith('local-name'): continue
            n=ctx
            if rnd.random()<.6 and st:
                q=root if '/'+a in e and len(st)>2 else ctx
                for s in st: q=q.get(s)
                q.val=b
        return out
    def walk(el,ctx,vs,d):
        count[0]+=1
        if count[0]>60000 or d>40: return
        vs=dict(vs)
        for c in el:
            if not isinstance(c.tag,str): continue
            t=c.tag
            for k,v in c.attrib.items():
                if t.startswith(XSL):
                    if k in('select','test') and t not in(XSL+'for-each',):
                        r=expr(ctx,v,vs)
                        if t in(XSL+'variable',XSL+'param') and r: vs[c.get('name')]=r[0]
                elif '{' in v:
                    for m in re.findall(r'\{([^}]*)\}',v): expr(ctx,m,vs)
            if t==XSL+'for-each':
                r=expr(ctx,c.get('select'),vs)
                walk(c,r[0] if r else ctx,vs,d+1)
                if r: r[0].rep=rnd.choice([1,2,3])
            elif t==XSL+'call-template':
                nv=dict(vs)
                for w in c.findall(XSL+'with-param'):
                    if w.get('select'):
                        r=expr(ctx,w.get('select'),vs)
                        if r: nv[w.get('name')]=r[0]
                    else: walk(w,ctx,vs,d+1)
                if c.get('name') in T: walk(T[c.get('name')],ctx,nv,d+1)
            else: walk(c,ctx,vs,d+1)
    G={}
    for c in T.get('#g',[]):
        if c.get('select'):
            r=expr(root,c.get('select'),G)
            if r: G[c.get('name')]=r[0]
    if '/' in T: walk(T['/'],root,G,0)
    def out(n,depth=0):
        r=[]
        for i in range(getattr(n,'rep',1)):
            e=E.Element(n.name)
            if n.ch:
                for c in n.ch:
                    if rnd.random()>.04: 
                        for x in out(c): e.append(x)
            else: e.text=n.val if n.val is not None else rnd.choice(['Nội dung & <%s>'%n.name,'12345','1','','x'])
            r.append(e)
        return r
    if not root.ch: return None
    # gốc: phần tử nhiều con nhất
    def size(n): return 1+sum(size(c) for c in n.ch)
    best=max(root.ch,key=lambda c:(c.name in('HSoThueDTu','TBaoThueDTu','DKyThueDTu'),size(c)))
    best.rep=1
    return out(best)[0]
if __name__=='__main__':
    ps=set()
    for f in os.listdir(SRC):
        if f.lower().endswith('.xml'):
            for e in E.parse(SRC+'/'+f).iter():
                if isinstance(e.tag,str) and e.tag.split('}')[-1] in('XSLT','PLucXSLT') and e.text:
                    ps.add(e.text.strip().replace('\\','/').lower())
    ps=sorted(p for p in ps if os.path.exists(L+'/'+p))
    print(len(ps),'mẫu')
    out=open('/home/claude/work/t/list.txt','w'); no=0
    for i,p in enumerate(ps):
        rnd=random.Random(i)
        try: x=gen(L+'/'+p,rnd)
        except Exception as ex: print('GEN',p,ex); x=None
        if x is None: no+=1; continue
        f='/home/claude/work/t/%d.xml'%i
        E.ElementTree(x).write(f,encoding='utf-8')
        out.write('%s\t%s\t/home/claude/work/t/%d.out\n'%(p,f,i))
    print('không sinh được',no)
