"""Models and renders the pets. Run: blender -b -P pets.py -- <out folder> <size> <samples> <kinds> <frames>"""
import bpy, sys, math, os
from mathutils import Vector, Euler
out,size,samples,kinds,frames=sys.argv[sys.argv.index('--')+1:]
size,samples=int(size),int(samples)
def srgb(h):
    c=[int(h[i:i+2],16)/255 for i in(0,2,4)]; return tuple(x/12.92 if x<=.04045 else((x+.055)/1.055)**2.4 for x in c)+(1,)
# body fur, light fur, ear or marking fur, iris
LOOK={'bear':('8a5a34','d9b48a','6f4526','3a2414'),'cat':('d9924f','fbe9d2','8a4418','7fa83a'),'dog':('d9ae74','fff3e2','8a532c','4a2c16'),
 'bunny':('cfc6bd','fbf7f2','b9aea4','4a3020'),'fox':('c9662f','fff4ea','3a2018','b9782a'),'panda':('f2eee8','fbf9f5','1c1b1d','2a1a10'),'penguin':('3c4a63','f6f7fa','2c374c','2a1a10')}
# Turned from -4 (left) to 4 (right), and the face.
FR={**{f'open{t}':(t/2,'open') for t in range(-4,5)},**{f'closed{t}':(t/2,'closed') for t in (-4,-2,0,2,4)},**{f:(0,f) for f in('happy','surprised','worried')}}
def mat(name,color,rough=.5,coat=0,sss=0):
    m=bpy.data.materials.new(name); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value=color; b.inputs['Roughness'].default_value=rough; b.inputs['Coat Weight'].default_value=coat; b.inputs['Coat Roughness'].default_value=.02
    if sss: b.inputs['Subsurface Weight'].default_value=sss; b.inputs['Subsurface Scale'].default_value=.05
    return m
def fur(name,color):
    """Coloured by the skin under each hair, with a little variation."""
    m=bpy.data.materials.new(name); m.use_nodes=True; t=m.node_tree; t.nodes.clear(); o=t.nodes.new('ShaderNodeOutputMaterial')
    h=t.nodes.new('ShaderNodeBsdfHairPrincipled'); h.parametrization='COLOR'; h.inputs['Roughness'].default_value=.38; h.inputs['Radial Roughness'].default_value=.45; h.inputs['Random Roughness'].default_value=.3
    a=t.nodes.new('ShaderNodeAttribute'); a.attribute_name='coat'; i=t.nodes.new('ShaderNodeHairInfo'); v=t.nodes.new('ShaderNodeHueSaturation'); r=t.nodes.new('ShaderNodeMapRange'); r.inputs['To Min'].default_value=.72; r.inputs['To Max'].default_value=1.18
    t.links.new(i.outputs['Random'],r.inputs['Value']); t.links.new(r.outputs[0],v.inputs['Value']); t.links.new(a.outputs['Color'],v.inputs['Color']); t.links.new(v.outputs[0],h.inputs['Color']); t.links.new(h.outputs[0],o.inputs['Surface']); return m
def ball(loc,r,scale=(1,1,1),rot=(0,0,0),m=None,name='b',seg=48):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=seg,ring_count=seg//2,location=loc,rotation=rot); o=bpy.context.object; o.name=name; o.scale=[r*s for s in scale]; bpy.ops.object.transform_apply(location=False,rotation=False,scale=True); bpy.ops.object.shade_smooth()
    if m: o.data.materials.append(m)
    return o
def join(parts,voxel=.045,smooth=10):
    bpy.ops.object.select_all(action='DESELECT')
    for p in parts: p.select_set(True)
    bpy.context.view_layer.objects.active=parts[0]; bpy.ops.object.join(); o=bpy.context.object
    bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
    r=o.modifiers.new('r','REMESH'); r.mode='VOXEL'; r.voxel_size=voxel; s=o.modifiers.new('s','SMOOTH'); s.factor=.6; s.iterations=smooth
    for m in('r','s'): bpy.ops.object.modifier_apply(modifier=m)
    bpy.ops.object.shade_smooth(); return o
def mix(a,b,t): t=max(0,min(1,t)); t=t*t*(3-2*t); return tuple(x+(y-x)*t for x,y in zip(a,b))
def grow(o,paint,length,count,seed=1,comb=(0,0,-.6),bald=None):
    """paint(point)->colour, bald(point)->0..1 hair density and length."""
    points=[v.co.copy() for v in o.data.vertices]
    # Hair only takes its colour from this older kind of colour layer.
    col=o.data.color_attributes.new('coat','BYTE_COLOR','CORNER'); shades=[paint(p) for p in points]
    for l in o.data.loops: col.data[l.index].color=shades[l.vertex_index]
    d=o.vertex_groups.new(name='d')
    for i,p in enumerate(points): d.add([i],1 if not bald else bald(p),'REPLACE')
    o.data.materials.clear(); skin=mat('skin',(1,1,1,1),.8); t=skin.node_tree; a=t.nodes.new('ShaderNodeAttribute'); a.attribute_name='coat'; t.links.new(a.outputs['Color'],t.nodes['Principled BSDF'].inputs['Base Color'])
    o.data.materials.append(skin); o.data.materials.append(fur('fur',None))
    o.modifiers.new('h','PARTICLE_SYSTEM'); ps=o.particle_systems[0]; ps.seed=seed; s=ps.settings; s.type='HAIR'; s.count=count//12; s.hair_length=length; s.hair_step=4; s.render_step=4; s.display_step=3
    s.use_advanced_hair=True; s.normal_factor=.010; s.object_align_factor=[c*.010 for c in comb]; s.factor_random=.004; s.hair_length=length
    s.child_type='SIMPLE'; s.rendered_child_count=12; s.child_radius=.05; s.child_roundness=.5; s.clump_factor=.25; s.roughness_1=.012; s.roughness_2=.02; s.roughness_endpoint=.015
    s.root_radius=1; s.tip_radius=.15; s.radius_scale=.0055; s.material=2
    ps.vertex_group_density='d'; ps.vertex_group_length='d'
def eye(x,y,z,r,iris,state,look,squash=1):
    """Glossy ball with an iris painted by angle, so it looks where it should."""
    m=bpy.data.materials.new('eye'); m.use_nodes=True; t=m.node_tree; b=t.nodes['Principled BSDF']; b.inputs['Roughness'].default_value=.05; b.inputs['Coat Weight'].default_value=1; b.inputs['Coat Roughness'].default_value=.0
    c=t.nodes.new('ShaderNodeTexCoord'); s=t.nodes.new('ShaderNodeSeparateXYZ'); ramp=t.nodes.new('ShaderNodeValToRGB'); e=ramp.color_ramp; dot=t.nodes.new('ShaderNodeVectorMath'); dot.operation='DOT_PRODUCT'
    g=Vector((look*.07,-1,-.02 if state!='worried' else .12)).normalized(); dot.inputs[1].default_value=g
    n=t.nodes.new('ShaderNodeVectorMath'); n.operation='NORMALIZE'; t.links.new(c.outputs['Object'],n.inputs[0]); t.links.new(n.outputs[0],dot.inputs[0]); t.links.new(dot.outputs['Value'],ramp.inputs[0])
    wide=.05 if state=='surprised' else 0
    pal=[(0,(.55,.5,.46,1)),(.50-wide,(.62,.58,.54,1)),(.53-wide,(.012,.008,.006,1)),(.60-wide,tuple(x*.35 for x in iris[:3])+(1,)),(.86,tuple(min(1,x*1.5) for x in iris[:3])+(1,)),(.90+wide,(.004,.003,.003,1)),(1,(.002,.002,.002,1))]
    e.elements[0].position,e.elements[0].color=pal[0]; e.elements[1].position,e.elements[1].color=pal[-1]
    for p,k in pal[1:-1]: e.elements.new(p).color=k
    t.links.new(ramp.outputs[0],b.inputs['Base Color'])
    return ball((x,y,z),r,(1,1,squash),m=m,name='eye')
def curve(points,thick,m):
    c=bpy.data.curves.new('c','CURVE'); c.dimensions='3D'; c.bevel_depth=thick; c.bevel_resolution=4; c.use_fill_caps=True; s=c.splines.new('BEZIER'); s.bezier_points.add(len(points)-1)
    for p,q in zip(s.bezier_points,points): p.co=q; p.handle_left_type=p.handle_right_type='AUTO'
    c.resolution_u=16; o=bpy.data.objects.new('c',c); bpy.context.collection.objects.link(o); c.materials.append(m); return o
def lamp(loc,power,size_,color=(1,1,1)):
    l=bpy.data.lights.new('l','AREA'); l.energy=power; l.size=size_; l.color=color; o=bpy.data.objects.new('l',l); bpy.context.collection.objects.link(o); o.location=loc; o.rotation_euler=(Vector((0,0,.1))-Vector(loc)).to_track_quat('-Z','Y').to_euler()

def build(kind,yaw,state):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    body,light,mark,iris=map(srgb,LOOK[kind]); dark=mat('dark',(.012,.008,.008,1),.25,.6); P=[]
    # The head: a skull, cheeks and a brow, melted into one form.
    if kind=='penguin': head=[ball((0,0,.02),1,(1.0,.92,.98)),ball((0,.02,-.45),.85,(1.05,.9,.7))]
    else:
        wide={'bear':1.06,'cat':1.08,'dog':.96,'bunny':.92,'fox':1.04,'panda':1.12}[kind]
        cheek=.44 if kind=='fox' else .56
        head=[ball((0,.05,.08 if kind!='fox' else .14),.96 if kind!='fox' else .88,(wide,.92,.93 if kind!='fox' else .86))]+[ball((s*(.42 if kind!='fox' else .40),-.18,-.28),cheek,(1.05,.9,.86)) for s in(-1,1)]
        snout={'bear':(.40,-.88,-.26,1.0,.95,.82),'cat':(.27,-.90,-.25,1.25,.8,.78),'dog':(.40,-1.0,-.27,.98,1.15,.84),'bunny':(.29,-.86,-.24,1.15,.85,.85),'fox':(.34,-1.04,-.30,.86,1.5,.72),'panda':(.38,-.88,-.28,1.05,.9,.8)}[kind]
        r,y,z,a,b,c=snout; head.append(ball((0,y,z),r,(a,b,c)))
    skull=join(head); 
    ears=[]
    for sgn in(-1,1):
        if kind in('bear','panda'): ears.append((ball((sgn*.72,.12,.80),.33,(1,.55,1),(0,sgn*.35,0)),(sgn*.72,-.03,.80),.19))
        elif kind in('cat','fox'):
            bpy.ops.mesh.primitive_cone_add(vertices=40,radius1=.43 if kind=='cat' else .40,radius2=.05,depth=.86 if kind=='cat' else 1.02,location=(sgn*.60,.08,.98),rotation=(-.12,sgn*.36,0)); o=bpy.context.object; o.scale=(1,.42,1); ears.append((o,(sgn*.60,-.05,.92),.2))
        elif kind=='dog': ears.append((ball((sgn*.98,.05,-.02),.42,(.42,.72,1.42),(0,-sgn*.20,0)),None,0))
        elif kind=='bunny': ears.append((ball((sgn*.36,.15,1.45),.30,(.86,.42,2.6),(-.08,sgn*(.16 if sgn<0 else .24),0)),(sgn*.36,0,1.4),.16))
    snz=-.26
    def paint(p):
        f=-p.y; w=0
        if kind=='penguin':
            d=min(math.hypot((abs(p.x)-.34)/.44,(p.z-.02)/.50),math.hypot(p.x/.62,(p.z+.50)/.52)); return mix(light,body,(d-.86)*5) if f>0 else body
        m=math.hypot(p.x/(.50 if kind!='fox' else .30),(p.z+.36)/.36); muzzle=mix(light,body,(m-.72)*2.2) if f>.35 else body
        if kind=='fox':
            d=(p.z+.12+abs(p.x)*.02)-abs(p.x)*.35; muzzle=mix(light,body,(d+.12)*6) if f>-.2 else body
        if kind=='panda':
            q=math.hypot((abs(p.x)-.40-(.10-p.z)*.18)/.25,(p.z-.08)/.32); return mix(mark,body,(q-.85)*4) if f>.2 else body
        if kind=='cat':
            stripe=max(0,math.cos(abs(p.x)*21))**2*(1 if p.z>.40 and abs(p.x)<.42 else 0)+max(0,math.cos((p.z+.05-abs(p.x)*.3)*17))**2*(1 if abs(p.x)>.64 and p.z>-.6 else 0)
            return mix(muzzle,mark,stripe*.85)
        if kind in('dog','bunny'):
            blaze=math.hypot(p.x/.16,max(0,.1-p.z)/2) if f>.3 else 9; return mix(light,muzzle,(blaze-.6)*2)
        return muzzle
    nose_z={'bear':-.10,'cat':-.13,'dog':-.10,'bunny':-.13,'fox':-.17,'panda':-.12}.get(kind,0); nose_y={'bear':-1.22,'cat':-1.10,'dog':-1.42,'bunny':-1.09,'fox':-1.52,'panda':-1.18}.get(kind,0)
    ex,ez,er={'bear':(.37,.10,.185),'cat':(.38,.08,.235),'dog':(.36,.10,.20),'bunny':(.42,.08,.215),'fox':(.36,.06,.19),'panda':(.37,.09,.18),'penguin':(.33,.10,.18)}[kind]
    if state=='surprised': er*=1.14
    # Where the eye meets the face.
    def surface(x,z):
        bpy.context.view_layer.update(); hit,loc,_,_=skull.ray_cast(Vector((x,-5,z)),Vector((0,1,0))); return loc.y if hit else -.9
    ey=surface(ex,ez)
    def bald(p):
        v=1.0
        if p.y<0:
            for s in(-1,1):
                d=math.hypot(p.x-s*ex,(p.z-ez)*(1.12 if p.z>ez else 1)); v=min(v,max(0,(d-er*.98)/.20))
            if kind!='penguin': v=min(v,max(.12,math.hypot(p.x/1.1,(p.z-nose_z))/.5*1.0)) if p.y<-.85 else v
            if state in('happy','surprised') and kind!='penguin' and p.y<-.5: v=min(v,max(0,(math.hypot(p.x,p.z-mouth)-.10)/.12))
        return max(0,min(1,v))
    mouth=nose_z-{'bear':.155,'cat':.09,'dog':.165,'bunny':.085,'fox':.12,'panda':.14}.get(kind,0)*1.25-.16
    L={'bear':.17,'cat':.13,'dog':.15,'bunny':.17,'fox':.18,'panda':.17,'penguin':.055}[kind]
    grow(skull,paint,L,150000,1,(0,.35,-.55),bald); P.append(skull)
    for n,(o,inner,r) in enumerate(ears):
        bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); bpy.context.view_layer.objects.active=o; e=join([o],.035,6)
        def epaint(p,inner=inner,sg=-1 if n==0 else 1):
            if kind in('dog','panda'): return mark
            if kind=='bear': return mix(light,mark,math.hypot(p.x-sg*.70,p.z-.80)/.2-.4) if p.y<-.02 else mark
            if kind=='cat': return mix(srgb('eec0a8'),body,math.hypot((p.x-sg*.58)/.19,(p.z-.88)/.36)*1.6-.9) if p.y<.04 else body
            if kind=='fox': return mix(srgb('f3dccb'),mark,math.hypot((p.x-sg*.57)/.17,(p.z-.86)/.40)*1.6-.9) if p.y<.04 else mark
            return mix(srgb('e9b3a8'),body,abs(p.x-sg*(.36+(p.z-1.45)*(.16 if sg<0 else .24)))/.15*1.6-.9) if p.y<.12 and p.z<2.05 else body
        grow(e,epaint,L*(.75 if kind!='dog' else 1.1),34000,5+n,(0,.1,-.2 if kind=='dog' else .35)); P.append(e)
    if state in('open','surprised','worried'):
        for s in(-1,1): P.append(eye(s*ex,ey+er*.62,ez,er*1.2,iris,state,yaw,1.0))
        lidm=mat('lid',tuple(x*.35 for x in (mark if kind=='panda' else body)[:3])+(1,),.6)
        for s in(-1,1):
            pts=[]
            for k in range(9):
                a=math.radians(200-220*k/8); tilt=(.05*s*math.cos(a) if state=='worried' else 0); X,Z=s*ex+math.cos(a)*er*.98,ez+math.sin(a)*er*.98; pts.append((X,surface(X,Z)-.012,Z-tilt))
            P.append(curve(pts,er*.075,dark if kind!='panda' else lidm))
    else:
        for s in(-1,1):
            up=1 if state=='happy' else -1; pts=[(s*ex+er*q,surface(s*ex+er*q,ez)-.05,ez+up*er*.55*(1-q*q)-up*er*.25) for q in(-1,-.6,0,.6,1)]
            P.append(curve(pts,.036,dark))
    if kind=='penguin':
        beak=mat('beak',srgb('e8912c'),.35,.4,.2); wide=.55 if state in('happy','surprised') else .30
        P+= [ball((0,-.98,-.16),.24,(1.05,1.25,.42),(.12,0,0),beak),ball((0,-.93,-.16-.10*(wide/.3)),.19,(1,1.1,.34),(-.25 if wide>.4 else 0,0,0),beak)]
    else:
        nm=mat('nose',srgb({'cat':'d07f78','bunny':'d98f8c'}.get(kind,'1b1413')),.32,.5,.1); nr={'bear':.155,'cat':.09,'dog':.165,'bunny':.085,'fox':.12,'panda':.14}[kind]
        nose=join([ball((0,nose_y,nose_z),nr,(1.25,.8,.75)),ball((0,nose_y+.02,nose_z-nr*.55),nr*.55,(1,.9,.8))],.012,6); nose.data.materials.clear(); nose.data.materials.append(nm); P.append(nose)
        bz=nose_z-nr*1.25; my=lambda x,z:surface(x,z)-.055
        wide={'happy':1.25,'surprised':.55,'worried':.8}.get(state,1.0); drop=.13 if state!='worried' else -.02
        if state in('happy','surprised'):
            r=.115 if state=='happy' else .10; m=ball((0,my(0,bz-.15)+.03,bz-.15),r,(1.2 if state=='happy' else .8,.45,1),m=mat('mouth',srgb('5a1c22'),.4),name='mouth'); P.append(m); P.append(ball((0,my(0,bz-.2)-.005,bz-.20),r*.62,(1.05,.4,.7),m=mat('tongue',srgb('e0777d'),.35,.4,.3)))
        P.append(curve([(0,my(0,bz+.05),bz+.05),(0,my(0,bz-.05),bz-.05)],.013,dark))
        for s in(-1,1): P.append(curve([(0,my(0,bz-.05),bz-.05),(s*.10*wide,my(s*.10*wide,bz-.05-drop*.8),bz-.05-drop*.8),(s*.21*wide,my(s*.21*wide,bz-.05-drop*.45),bz-.05-drop*.45)],.015,dark))
        if kind in('cat','bunny','fox'):
            wm=mat('whisker',(.9,.88,.85,1),.4)
            for s in(-1,1):
                for q in(-1,0,1): P.append(curve([(s*.22,surface(.22,-.3)-.02,-.27+q*.05),(s*.62,-1.02,-.24+q*.11),(s*1.12,-.88,-.30+q*.20)],.0055,wm))
    # Everything turns with the head.
    pivot=bpy.data.objects.new('head',None); bpy.context.collection.objects.link(pivot)
    for p in P: p.parent=pivot
    pivot.rotation_euler=Euler((.03 if state!='worried' else .13,(.06 if state=='happy' else 0)-yaw*.03,yaw*.21))
    sc=bpy.context.scene; tall=kind=='bunny'
    cam=bpy.data.cameras.new('c'); cam.type='PERSP'; cam.lens=85; co=bpy.data.objects.new('c',cam); bpy.context.collection.objects.link(co); sc.camera=co
    mid,far={'bunny':(.62,11.6),'cat':(.20,8.4),'fox':(.22,8.6)}.get(kind,(.03,7.9)); co.location=(0,-far,mid+.25); co.rotation_euler=(Vector((0,0,mid))-co.location).to_track_quat('-Z','Y').to_euler()
    lamp((-3.2,-4.2,4.2),420,2.6,(1,.95,.88)); lamp((4,-3.2,1.2),130,3.5,(.85,.92,1)); lamp((1.5,3.8,3.6),520,2,(.9,.95,1)); lamp((-3,3,1.5),240,2,(1,.9,.8))
    w=bpy.data.worlds.new('w'); sc.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.55,.6,.7,1); w.node_tree.nodes['Background'].inputs[1].default_value=.55
    sc.render.engine='CYCLES'; sc.cycles.samples=samples; sc.cycles.use_denoising=True; sc.cycles.device='CPU'; sc.cycles.max_bounces=8; sc.render.film_transparent=True; sc.render.resolution_x=sc.render.resolution_y=size; sc.render.image_settings.file_format='PNG'; sc.render.image_settings.color_mode='RGBA'; sc.view_settings.view_transform='AgX'; sc.view_settings.look='AgX - Medium High Contrast'; sc.view_settings.exposure=.35
    sc.cycles_curves.shape='RIBBONS'; sc.render.threads_mode='FIXED'; sc.render.threads=10
for kind in kinds.split(','):
    for f in (FR if frames=='all' else frames.split(',')):
        path=os.path.join(out,f'{kind}_{f}.png')
        if os.path.exists(path) and frames=='all': continue
        build(kind,*FR[f]); bpy.context.scene.render.filepath=path; bpy.ops.render.render(write_still=True); print('DONE',path,flush=True)
