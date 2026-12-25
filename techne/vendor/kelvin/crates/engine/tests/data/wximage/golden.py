import wx, os, json, base64, sys, struct
app=wx.App(False)
D='C:/kelvin-build/tmp-interchange/wxfix'
TMP='C:/kelvin-build/tmp-interchange/wxp/o.png'
def b64(b): return base64.b64encode(b).decode()
def save(img):
    assert img.SaveFile(TMP, wx.BITMAP_TYPE_PNG)
    return open(TMP,'rb').read()
def opts(img):
    return {'x':img.GetOptionInt(wx.IMAGE_OPTION_RESOLUTIONX),'y':img.GetOptionInt(wx.IMAGE_OPTION_RESOLUTIONY),'unit':img.GetOptionInt(wx.IMAGE_OPTION_RESOLUTIONUNIT)}
def rec(img):
    r={'w':img.GetWidth(),'h':img.GetHeight(),'rgb':b64(bytes(img.GetData())),'alpha':b64(bytes(img.GetAlpha())) if img.HasAlpha() else None,
       'mask':[img.GetMaskRed(),img.GetMaskGreen(),img.GetMaskBlue()] if img.HasMask() else None,'opts':opts(img)}
    return r
out={}
quiet=wx.LogNull()
for f in sorted(os.listdir(D)):
    data=open(f'{D}/{f}','rb').read()
    img=wx.Image(); 
    stream=wx.lib if False else None
    ok=img.LoadFile(f'{D}/{f}')
    e={'ok':ok}
    if ok:
        e['loaded']=rec(img)
        e['png']=b64(save(img))
        if not f.startswith('big'):
            ops={}
            def rot(cw):
                o=opts(img); r=img.Rotate90(cw)
                r.SetOption(wx.IMAGE_OPTION_RESOLUTIONUNIT,o['unit']); r.SetOption(wx.IMAGE_OPTION_RESOLUTIONX,o['x']); r.SetOption(wx.IMAGE_OPTION_RESOLUTIONY,o['y'])
                return r
            def mir(h):
                r=img.Copy(); w=r.GetWidth(); hh=r.GetHeight()
                d=r.GetDataBuffer(); a=r.GetAlphaBuffer() if r.HasAlpha() else None
                db=bytearray(d); ab=bytearray(a) if a is not None else None
                if h:
                    for y in range(hh):
                        for x in range(w//2):
                            i=(y*w+x)*3; j=(y*w+(w-1-x))*3
                            db[i:i+3],db[j:j+3]=db[j:j+3],db[i:i+3]
                            if ab is not None: ab[y*w+x],ab[y*w+w-1-x]=ab[y*w+w-1-x],ab[y*w+x]
                else:
                    rows=[bytes(db[y*w*3:(y+1)*w*3]) for y in range(hh)][::-1]; db=bytearray(b''.join(rows))
                    if ab is not None:
                        ar=[bytes(ab[y*w:(y+1)*w]) for y in range(hh)][::-1]; ab=bytearray(b''.join(ar))
                d[:]=db
                if ab is not None: a[:]=ab
                return r
            ops['rot_cw']=rot(True); ops['rot_ccw']=rot(False)
            ops['mir_h']=mir(True); ops['mir_v']=mir(False)
            ops['grey']=img.ConvertToGreyscale()
            for k,v in ops.items():
                e[k]={'opts':opts(v),'png':b64(save(v))}
    out[f]=e
    if f.startswith('__'): continue
    print(f,ok, e.get('loaded',{}).get('opts'), 'alpha' if ok and e['loaded']['alpha'] else '', 'mask' if ok and e['loaded']['mask'] else '')
sweep={}
for unit,name in ((wx.IMAGE_RESOLUTION_INCHES,'in'),(wx.IMAGE_RESOLUTION_CM,'cm')):
    vals=[]
    for v in range(1,2001):
        im=wx.Image(2,2); im.SetData(bytes(12)); im.SetOption(wx.IMAGE_OPTION_RESOLUTIONUNIT,unit); im.SetOption(wx.IMAGE_OPTION_RESOLUTION,v)
        im.SaveFile(TMP,wx.BITMAP_TYPE_PNG); b=open(TMP,'rb').read(); at=8; val=None
        while at<len(b):
            n=struct.unpack('>I',b[at:at+4])[0]
            if b[at+4:at+8]==b'pHYs': val=struct.unpack('>I',b[at+8:at+12])[0]
            at+=12+n
        vals.append(val)
    sweep[name]=vals
out['__sweep__']=sweep
json.dump(out,open('C:/kelvin-build/tmp-interchange/wxp/golden.json','w'))
