"""Run from repo root with blender -b -P tools/slice/spell_icons.py."""
import bpy as b
import os
import math
b.ops.wm.read_factory_settings(use_empty=True)
s=b.context.scene
s.render.engine='CYCLES'
s.cycles.samples=5
s.cycles.use_denoising=False
s.view_settings.view_transform='Standard'
s.render.film_transparent=True
s.world=b.data.worlds.new('studio')
s.world.use_nodes=True
s.world.node_tree.nodes.get('Background').inputs[0].default_value=(.14,.14,.15,1)
s.render.resolution_percentage=100
b.ops.object.camera_add(location=(0,0,3))
s.camera=b.context.object
s.camera.data.type='ORTHO'
s.camera.data.ortho_scale=.46
s.render.resolution_x=s.render.resolution_y=72
s.render.image_settings.color_mode='RGBA'
b.ops.object.light_add(type='SUN',location=(0,0,1))
l=b.context.object
l.data.energy=2.7
l.rotation_euler=(.4,-.55,0)
l.data.angle=.2
names='bolt sever silk impulse perception sail bind float light construct pursuit'.split()
for i,n in enumerate(names):
    name='graft_'+n
    b.ops.import_scene.gltf(filepath=os.path.abspath('godot/models/items/'+name+'.glb'))
    o=b.context.selected_objects[0]
    for m in o.data.materials:
        nodes=m.node_tree.nodes
        tex=next(node for node in nodes if node.type=='TEX_IMAGE')
        tex.interpolation='Closest'
        bsdf=next(node for node in nodes if node.type=='BSDF_PRINCIPLED')
        m.node_tree.links.new(tex.outputs[0],bsdf.inputs['Base Color'])
        bsdf.inputs['Specular IOR Level'].default_value=.12
    o.rotation_mode='ZXY'
    o.rotation_euler=(-1.07 if n in ('impulse','construct') else -1.36,0,.28 if n=='construct' else -.18)
    from mathutils import Vector
    if n=='bolt':o.rotation_euler.y=-.5
    if n=='silk':o.rotation_euler.y=-.97
    o.location=-(o.rotation_euler.to_matrix() @ Vector((0,0,max(v.co.z for v in o.data.vertices)/2)))
    s.render.filepath=os.path.abspath('godot/ui/art/items/'+name+'.png')
    b.ops.render.render(write_still=True)
    o.location.x+=.46*((i%4)-1.5)
    o.location.y+=.46*(1-i//4)
s.render.film_transparent=False
s.world.node_tree.nodes.get('Background').inputs[0].default_value=(.019,.037,.047,1)
s.camera.data.ortho_scale=.46*4
s.render.resolution_x=1440
s.render.resolution_y=1080
s.render.filepath=os.path.abspath('spell_review.png')
b.ops.render.render(write_still=True)
