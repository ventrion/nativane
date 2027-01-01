# Trial only: what a generator would write, from the spec.
import tomllib,sys
s=tomllib.load(open('../../spec/nativane.toml','rb'))
pas=lambda x:''.join(p[:1].upper()+p[1:] for p in x.split('_'))
def snake(n):
    o=''
    for c in n: o+=('_' if c.isupper() and o else '')+c.lower()
    return o
ps={p['name']:p for p in s['property']}; gr={g['name']:g for g in s['group']}; enums={e['name'] for e in s['enum']}
CS={'bool':'bool','f64':'double','string':'string','shortcut':'string','strings':'IReadOnlyList<string>','bytes':'ReadOnlyMemory<byte>','length':'Length','insets':'Insets'}
NT={'bool':'int','f64':'double','string':'byte*, nuint','shortcut':'byte*, nuint','strings':'byte**, nuint*, nuint','bytes':'void*, nuint','length':'double','insets':'double, double, double, double','enum':'int','node':'ulong'}
AT='[CallerFilePath] string file = "", [CallerLineNumber] int line = 0'
o=[];n=[]
doc=lambda d,i='    ':i+'/// <summary>'+d.replace('&','&amp;').replace('<','&lt;').replace('`','')+'</summary>'
o.append('using System.Runtime.CompilerServices;\nnamespace Nativane;\n#nullable enable\n')
for e in s['enum']:
    o+= [doc(e['doc'],''),f"public enum {e['name']}\n{{"]
    for v in e['values']: o+=[doc(v['doc']),f"    {pas(v['name'])} = {v['code']},"]
    o.append('}')
def imp(f,a,r='int'):
    args=', '.join(f'{t.strip()} a{i}' for i,t in enumerate(a.split(',')))
    n.append(f'    [LibraryImport(Lib)] internal static partial {r} {f}({args});')
BIND='ulong, ulong*, nuint, delegate* unmanaged<void*@ ulong@ void>, void*, delegate* unmanaged<void*@ void>'
ui=[]
for k in s['kind']:
    K=k['name'];kk=snake(K)
    items='item' in k['groups']
    only=k.get('only_in');ifs=['Node']
    if items: ifs.append('IItem')
    for t in only or []: ifs.append(f'I{t}Child')
    if K=='Separator': ifs.append('IMenuChild')
    o+=[doc(k['doc'],''),f"public sealed unsafe class {K} : {', '.join(ifs)}\n{{",f"    internal {K}(Ui ui, ulong handle) : base(ui, handle) {{ }}"]
    imp(f'nva_{kk}_new','ulong','ulong')
    ui+=[doc(k['doc']),f'    public {K} {K}({AT}) => new(this, Made(Native.nva_{kk}_new(App), "Ui.{K}", file, line));']
    for p in [x for g in k['groups'] for x in gr[g]['properties']]+k.get('properties',[]):
        q=ps[p];nm=q.get('spelled',p);t=q['type'];P=pas(nm);d=q['doc']
        if t=='node':
            imp(f'nva_{kk}_set_{nm}','ulong, ulong')
            o+=[doc(d),f'    public {K} {P}(Node node, {AT}) {{ Check(Native.nva_{kk}_set_{nm}(Handle, node.Handle), "{K}.{P}", file, line); return this; }}'];continue
        nt='enum' if t in enums else t; ct=t if t in enums else CS[t]
        imp(f'nva_{kk}_set_{nm}','ulong, '+NT[nt])
        imp(f'nva_{kk}_bind_{nm}',BIND)
        n[-1]=n[-1].replace('@',',')
        pre='params ' if t=='strings' else ''
        if t=='strings':
            o+=[doc(d),f'    public {K} {P}(params IReadOnlyList<string> value) {{ Set(&Native.nva_{kk}_set_{nm}, value, "{K}.{P}", "", 0); return this; }}']
        else:
            v=f'(int)value' if nt=='enum' else 'value'
            o+=[doc(d),f'    public {K} {P}({ct} value, {AT}) {{ Set(&Native.nva_{kk}_set_{nm}, {v}, "{K}.{P}", file, line); return this; }}']
            if t in('length','insets'): o+=[doc(d),f'    public {K} {P}(double value, {AT}) => {P}(({ct})value, file, line);']
        for st in ([ct,'double'] if t in('length','insets') else [ct]):
            pas_=('Pass.Enum' if nt=='enum' else 'Pass.'+nt.capitalize())
            fn=f'static (o, v) => {pas_}(o, '+('(int)v' if nt=='enum' else 'v')+')'
            o+=[doc(d+' Follows the signal.'),f'    public {K} {P}(Signal<{st}> signal, {AT}) {{ Bind(&Native.nva_{kk}_bind_{nm}, signal, {fn}, "{K}.{P}", file, line); return this; }}']
    for e in k.get('events',[]):
        E='On'+pas(e['name']);ty=None
        if 'property' in e: ty=ps[e['property']]['type']
        elif 'payload' in e: ty=e['payload']['type']
        sh={None:'Event','string':'String','bool':'Bool','f64':'F64','strings':'Strings','length':'F64'}[ty]
        if k['name'] in('OpenDialog','SaveDialog') and e['name']=='confirm': pass
        ct=CS.get(ty); nat={'Event':'','String':'byte*@ nuint@ ','Bool':'int@ ','F64':'double@ ','Strings':'byte**@ nuint*@ nuint@ '}[sh]
        imp(f'nva_{kk}_on_{e["name"]}',f'ulong, delegate* unmanaged<void*@ ulong@ {nat}void>, void*, delegate* unmanaged<void*@ void>'); n[-1]=n[-1].replace('@',',')
        for a,b in (('Action'+(f'<{ct}>' if ct else ''),''),('Func<'+(ct+', ' if ct else '')+'Task>','')):
            o+=[doc(f'Runs when {e["name"]} happens.'),f'    public {K} {E}({a} handler, {AT}) {{ Check(Native.nva_{kk}_on_{e["name"]}(Handle, &Callbacks.{sh}, Callbacks.Hold(Ui, handler, "{K}.{E}", file, line), &Callbacks.Release), "{K}.{E}", file, line); return this; }}']
    if k['children']!='none':
        ch=('I'+K+'Child') if 'takes' in k else 'IItem'
        if K=='Window': ch='IItem'
        if K=='Tabs': ch='ITabsChild'
        o.append(f'    public {K} Child({ch} child, {AT}) {{ Append((Node)child, "{K}.Child", file, line); return this; }}')
        if k['children']=='any':
            o.append(f'    public {K} Children(params {ch}[] children) {{ foreach (var c in children) Append((Node)c, "{K}.Children", "", 0); return this; }}')
            o.append(f'    public {K} Children(IEnumerable<{ch}> children, {AT}) {{ foreach (var c in children) Append((Node)c, "{K}.Children", file, line); return this; }}')
    if k.get('focusable'): o.append(f'    public {K} Focus({AT}) {{ Check(Native.nva_node_focus(Handle), "{K}.Focus", file, line); return this; }}')
    if any(e['name']=='closed' for e in k.get('events',[])): o.append(f'    public void Close({AT}) => Check(Native.nva_node_close(Handle), "{K}.Close", file, line);')
    o.append('}')
pars={t for k in s['kind'] for t in k.get('only_in',[])}|{k['name'] for k in s['kind'] if 'takes' in k}
for t in sorted(pars): o.append(f'public interface I{t}Child {{ }}')
o.append('public interface IItem { }')
o.append('public sealed unsafe partial class Ui\n{'); o+=ui; o.append('}')
open('Nativane/Generated.cs','w',encoding='utf-8').write('\n'.join(o)+'\n')
open('Nativane/Native.g.cs','w',encoding='utf-8').write('using System.Runtime.InteropServices;\nnamespace Nativane;\ninternal static unsafe partial class Native\n{\n'+'\n'.join(n)+'\n}\n')
