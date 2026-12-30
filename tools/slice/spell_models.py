"""Build the small spell meshes with self-contained, point-sampled material atlases.

Run from the repository root with Python and numpy. Coordinates are Y up.
The inventory rests on y=0. Flying meshes look down -Z.
"""
import json
from math import sin, cos, tau
from pathlib import Path
from struct import pack
import zlib
import numpy as np

PALETTES = {
    'ember':'600e12 b72c13 f86616 ffa322 fff68a',
    'gold':'592416 a74d1d e78823 ffc350 fff0a2',
    'bone':'44252c 986047 e2aa65 ffe3a0 fff6d5',
    'red':'440f20 831127 cc2424 ff4b24 ff9843',
    'jade':'053338 087157 2abf81 67e8ac cdffe5',
    'leaf':'192526 355e17 6e9d23 c1dc44 fbf792',
    'bark':'230f1b 4d2221 94402b c27237 f9b94c',
    'aqua':'072942 12637a 19a1ab 63e7df d3ffff',
    'blue':'10162a 203550 345c83 64a3cb c7f6ff',
    'sky':'11314b 1f7199 45afde 97eaff efffff',
}
faces=[]
def rod(points,widths,colors,n=5,flat=1):
    """A tapered tube. A zero-radius end becomes a single vertex."""
    p=np.array(points,float)
    rings=[]
    for i,(v,r) in enumerate(zip(p,widths)):
        d=p[min(i+1,len(p)-1)]-p[max(0,i-1)]
        d/=np.linalg.norm(d)
        u=np.cross(d,[0,0,1] if abs(d[2])<.95 else [0,1,0])
        u/=np.linalg.norm(u)
        w=np.cross(d,u)
        rings.append([v+r*(cos(a)*u+sin(a)*w*flat) for a in np.arange(n)*tau/n])
    for i,(a,b) in enumerate(zip(rings,rings[1:])):
        for j in range(n):
            k=(j+1)%n
            col=colors if isinstance(colors,str) else colors[i]
            if widths[i]: faces.append(([a[j],a[k],b[k]],col,0))
            if widths[i+1]: faces.append(([a[j],b[k],b[j]],col,1))
    for i in [0,-1]:
        if widths[i]:
            ring=rings[i][::1 if i else -1]
            for k in range(1,n-1):
                faces.append(([ring[0],ring[k],ring[k+1]],colors if isinstance(colors,str) else colors[i],0))

def gem(x,y,z,r,c,n=6):
    rod([(x,y-r,z),(x,y-r*.1,z),(x,y+r*.45,z),(x,y+r,z)],[0,r,.82*r,0],c,n)

def ring(y,r,w,c,n=8):
    rod([(r*cos(a),y,r*sin(a)) for a in np.linspace(0,tau,n+1)],[w]*(n+1),c,3)

def chunk(label,data):
    return pack('>I',len(data))+label+data+pack('>I',zlib.crc32(label+data))

def atlas():
    # Directional stepped grain, deep seam, one broken highlight along the exposed edge.
    image=[]
    for j in range(8):
        for y in range(8):
            row=bytearray([0])
            for palette in PALETTES.values():
                colors=palette.split()
                for x in range(16):
                    h=(x//3*19+y*5+j*7)%13
                    value=2+(y in (1,2))-(y>=6)+(h<=2)-(h>=11)
                    if y==0 and (x+j)%13<6:value=4
                    row+=bytes.fromhex(colors[value])
            image.append(row)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',pack('>IIBBBBB',160,64,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(image),9))+chunk(b'IEND',b'')

def write(name,flight=False):
    positions=[];uv=[];colors=[];normals=[]
    for i,(tri,c,side) in enumerate(faces):
        x=list(PALETTES).index(c)*16
        y=((i//2)%8)*8
        uv.extend([((x+a+.5)/160,(y+b+.5)/64) for a,b in ([(0,7),(0,0),(15,0)] if not side else [(0,7),(15,0),(15,7)])])
        rgb=np.frombuffer(bytes.fromhex(PALETTES[c].split()[2]),dtype='u1')/255.
        colors.extend([list(rgb**2.2)+[0. if flight else 1.]]*3)
        positions.extend(tri)
    p=np.array(positions)
    p-=(p.min(0)+p.max(0))/2
    p*=(.55 if flight else .36)/np.ptp(p,axis=0).max()
    if flight:
        p=np.stack([p[:,2],p[:,1],-p[:,0]],axis=1)
    else:p[:,1]-=p[:,1].min()
    for a,b,c in p.reshape(-1,3,3):
        n=np.cross(b-a,c-a)
        assert np.linalg.norm(n)>1e-10
        normals.extend([n/np.linalg.norm(n)]*3)
    buf=bytearray();views=[];acc=[]
    def view(data):
        views.append(dict(buffer=0,byteOffset=len(buf),byteLength=len(data)))
        buf.extend(data);buf.extend(bytes(-len(buf)%4))
    for data in [p,normals,uv,colors]:
        a=np.asarray(data,dtype='<f4')
        acc.append(dict(bufferView=len(views),componentType=5126,count=len(a),type='VEC'+str(a.shape[1]),min=a.min(0).tolist(),max=a.max(0).tolist()))
        view(a.tobytes())
    view(atlas())
    mat=dict(name='painted',doubleSided=True,pbrMetallicRoughness=dict(baseColorTexture=dict(index=0),metallicFactor=0,roughnessFactor=.85))
    doc=dict(asset=dict(version='2.0'),scene=0,scenes=[dict(nodes=[0])],nodes=[dict(mesh=0,name=name)],
        meshes=[dict(primitives=[dict(attributes=dict(POSITION=0,NORMAL=1,TEXCOORD_0=2,COLOR_0=3),material=0)])],
        materials=[mat],textures=[dict(source=0,sampler=0)],samplers=[dict(magFilter=9728,minFilter=9728)],
        images=[dict(bufferView=4,mimeType='image/png')],buffers=[dict(byteLength=len(buf))],accessors=acc,bufferViews=views)
    j=json.dumps(doc,separators=(',',':')).encode();j+=b' '*(-len(j)%4)
    out=Path('godot/models')/('spells' if flight else 'items')/(name+'.glb')
    out.parent.mkdir(parents=True,exist_ok=True)
    out.write_bytes(pack('<4sIIII',b'glTF',2,len(j)+len(buf)+28,len(j),0x4e4f534a)+j+pack('<I4s',len(buf),b'BIN\0')+buf)
    print(name,len(faces))
    if not flight:faces.clear()

rod([(-1,0,0),(-.67,0,0),(-.31,0,0),(.75,0,0),(1.35,0,0)],[0,.42,.36,.115,0],['red','ember','ember','gold'],6)
rod([(-.73,.16,.30),(-.36,.12,.32),(1.35,0,0)],[0,.075,0],'bone',3)
write('sap_dart',True)
write('graft_bolt')
rod([(-1,0,0),(-.38,0,0),(.17,0,0),(1,0,0)],[0,.5,.48,0],'aqua',6)
for i in range(3):
    a=np.linspace(0,tau,8)
    rod([(-.65+i*.37+.28*t/tau,.46*cos(t),.46*sin(t)) for t in a],[.066]*8,'bone',3)
write('spindle',True)
write('graft_silk')
rod([(-.1,.9,0),(-.71,.58,0),(-.9,0,0),(-.52,-.43,0),(.94,-.76,0)],[0,.22,.26,.2,0],['bone','gold','ember','red'],5,.5)
for i in range(3):
    rod([(-.47+.3*i,-.405-.09*i,0),(-.32+.3*i,-.14-.11*i,0)],[.093,0],'red',3)
write('graft_sever')
for j in range(3):ring(-.54+j*.48,.86-.20*j,.115,'red' if j<2 else 'gold',7)
gem(0,.1,0,.41,'ember',5)
write('graft_impulse')
gem(0,0,0,.48,'jade')
for k in range(8):
    a=k*tau/8
    rod([(.42*cos(a),.34*sin(a),0),(.61*cos(a),.46*sin(a),0),(1.12*cos(a),.86*sin(a),0)],[.16,.18,0],['aqua','jade'],4)
gem(0,0,.4,.22,'blue',4)
write('graft_perception')
for i in [-1,1]:
    rod([(0,-.63,0),(.42*i,-.13,0),(.76*i,.56,0),(1.05*i,1.06,0)],[.08,.35,.26,0],['blue','sky','bone'],5,.34)
    rod([(0,-.6,.09),(.42*i,-.12,.15),(.84*i,.62,.1)],[.07,.08,0],'gold',3)
rod([(0,-1,0),(0,0,0),(0,.48,0)],[0,.13,0],'jade',5)
write('graft_sail')
for i in [-1,1]:
    rod([(.07*i,-.93,0),(.69*i,-.41,0),(.82*i,.2,0),(.52*i,.77,0),(.22*i,1.,0)],[.12,.25,.24,.14,0],['blue','blue','jade','bone'],5)
gem(0,.11,0,.37,'ember')
gem(0,-.88,0,.21,'jade',4)
write('graft_float')
for k in range(3):
    a=k*tau/3+.32
    rod([(r*cos(a+u),r*sin(a+u),z) for r,u,z in [(.03,0,-.17),(.51,0,0),(.88,.47,.03),(.9,.96,.07),(.59,1.26,.15)]],[.15,.23,.17,.11,0],['bark','leaf','leaf','gold'],5)
    rod([(.67*cos(a+.22),.67*sin(a+.22),0),(1.14*cos(a+.04),1.14*sin(a+.04),.08)],[.12,0],'leaf',4)
gem(0,0,.15,.28,'gold',5)
write('graft_bind')
gem(0,-.13,0,.55,'gold')
for i in range(4):
    a=tau*i/4
    rod([(0,.42,0),(.49*cos(a),.23,.49*sin(a)),(.74*cos(a),-.41,.74*sin(a))],[.11,.245,0],'ember',4)
rod([(0,.4,0),(.1,.75,0),(.62,.94,0)],[.11,.19,0],'leaf',4)
write('graft_light')
for i in range(3):
    x=(i-1)*.5
    rod([(x,-.78,0),(x,.41+.2*i,0),(x,.55+.2*i,0)],[.36,.36,.29],['bark','bone'],4)
for y in [-.43,.13]:
    rod([(-.89,y,.24),(.89,y,.24)],[.36,.36],'gold',4,.34)
write('graft_construct')
for i in [-1,1]:
    rod([(-.88,i*.84,0),(-.11,.48*i,0),(.88,0,0)],[0,.23,.07],['aqua','gold'],5)
gem(-.43,0,0,.28,'jade')
write('graft_pursuit')
