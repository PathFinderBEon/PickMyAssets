# SPDX-License-Identifier: GPL-3.0-or-later
"""Lancé par PickMyAssets dans un Blender en arrière-plan. N'enregistre JAMAIS de .blend :
ouvre ou importe chaque fichier, rend une image 256x256 (Workbench) dans le cache, et passe au suivant."""
import os, sys, math
import bpy
from mathutils import Vector


def importer(p):
    ext = p.rsplit(".", 1)[-1].lower()
    if ext == "blend":
        bpy.ops.wm.open_mainfile(filepath=p, load_ui=False, use_scripts=False)
        return
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if ext == "fbx":
        try:
            bpy.ops.wm.fbx_import(filepath=p)
        except Exception:
            bpy.ops.import_scene.fbx(filepath=p)
    elif ext == "obj":
        bpy.ops.wm.obj_import(filepath=p)
    elif ext in ("glb", "gltf"):
        bpy.ops.import_scene.gltf(filepath=p)
    elif ext == "stl":
        bpy.ops.wm.stl_import(filepath=p)
    elif ext == "ply":
        bpy.ops.wm.ply_import(filepath=p)
    elif ext.startswith("usd"):
        bpy.ops.wm.usd_import(filepath=p)
    elif ext == "abc":
        bpy.ops.wm.alembic_import(filepath=p, as_background_job=False)


def reglages(sc, sortie):
    r = sc.render
    r.resolution_x = r.resolution_y = 256
    r.resolution_percentage = 100
    r.film_transparent = True
    r.use_compositing = r.use_sequencer = r.use_border = False
    r.use_stamp = False
    try:
        r.image_settings.media_type = "IMAGE"
    except Exception:
        pass
    r.image_settings.file_format = "PNG"
    r.image_settings.color_mode = "RGBA"
    r.filepath = sortie
    r.use_file_extension = False


def rendre_materiau(_sc, sortie):
    """.blend sans objet (matériau BlenderKit par exemple) : le matériau sur une sphère, avec EEVEE."""
    mats = [m for m in bpy.data.materials if not m.is_grease_pencil]
    mats.sort(key=lambda m: (m.asset_data is None, not m.use_nodes))
    if not mats:
        raise RuntimeError(os.environ.get("PICKMYASSETS_VIDE", "no object or material in this .blend"))
    sc = bpy.data.scenes.new("pickmyassets")
    bpy.context.window.scene = sc
    import bmesh
    me = bpy.data.meshes.new("pickmyassets")
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")  # à créer AVANT la sphère, sinon calc_uvs ne remplit rien
    bmesh.ops.create_uvsphere(bm, u_segments=64, v_segments=32, radius=1, calc_uvs=True)
    for f in bm.faces:
        f.smooth = True
    for f in bm.faces:
        for b in f.loops:
            b[uv].uv = (b[uv].uv[0] * 2, b[uv].uv[1])
    bm.to_mesh(me)
    bm.free()
    me.materials.append(mats[0])
    sc.collection.objects.link(bpy.data.objects.new("pickmyassets", me))
    for rot, force in (((0.7, 0.2, 0.6), 3.5), ((1.1, 0, -1.2), 1.2)):
        l = bpy.data.lights.new("pickmyassets", "SUN")
        l.energy = force
        l.angle = 0.3
        o = bpy.data.objects.new("pickmyassets", l)
        o.rotation_euler = rot
        sc.collection.objects.link(o)
    w = bpy.data.worlds.new("pickmyassets")
    w.use_nodes = True
    fond = next((n for n in w.node_tree.nodes if n.type == "BACKGROUND"), None)
    if fond:
        fond.inputs[0].default_value = (0.55, 0.58, 0.62, 1)
        fond.inputs[1].default_value = 0.6
    sc.world = w
    cam = bpy.data.cameras.new("pickmyassets")
    cam.type = "ORTHO"
    cam.ortho_scale = 2.1
    c = bpy.data.objects.new("pickmyassets", cam)
    c.location = (0, -5, 0)
    c.rotation_euler = (math.pi / 2, 0, 0)
    sc.collection.objects.link(c)
    sc.camera = c
    for moteur in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
        try:
            sc.render.engine = moteur
            break
        except TypeError:
            pass
    try:
        sc.eevee.taa_render_samples = 16
    except Exception:
        pass
    reglages(sc, sortie)
    bpy.ops.render.render(write_still=True, scene=sc.name)


def rendre(sortie):
    sc = bpy.context.scene
    vl = bpy.context.view_layer
    vl.update()
    dg = bpy.context.evaluated_depsgraph_get()
    pts = []
    for inst in dg.object_instances:
        o = inst.object
        if o.type not in {"MESH", "CURVE", "SURFACE", "FONT", "META"} or not inst.show_self:
            continue
        if o.original.hide_render:
            continue
        pts += [inst.matrix_world @ Vector(c) for c in o.bound_box]
    if not pts:
        return rendre_materiau(sc, sortie)
    mini = Vector([min(p[i] for p in pts) for i in range(3)])
    maxi = Vector([max(p[i] for p in pts) for i in range(3)])
    centre = (mini + maxi) / 2
    rayon = max((maxi - mini).length / 2, 1e-5)

    direction = Vector((0.75, -1.0, 0.55)).normalized()
    rot = direction.to_track_quat("Z", "Y")
    inv = rot.inverted()
    loc = [inv @ (p - centre) for p in pts]
    x = [v.x for v in loc]
    y = [v.y for v in loc]
    cam = bpy.data.cameras.new("pickmyassets")
    cam.type = "ORTHO"
    cam.ortho_scale = max(max(x) - min(x), max(y) - min(y), 1e-5) * 1.08
    cam.clip_start = rayon * 0.01
    cam.clip_end = rayon * 10
    ob = bpy.data.objects.new("pickmyassets", cam)
    sc.collection.objects.link(ob)
    ob.rotation_mode = "QUATERNION"
    ob.rotation_quaternion = rot
    ob.location = centre + rot @ Vector(((max(x) + min(x)) / 2, (max(y) + min(y)) / 2, rayon * 4))
    sc.camera = ob

    textures = False
    for img in list(bpy.data.images):
        if img.source not in {"FILE", "TILED"}:
            continue
        if img.packed_file or os.path.exists(bpy.path.abspath(img.filepath, library=img.library)):
            textures = True
        elif not img.library:
            bpy.data.images.remove(img)
    sc.render.engine = "BLENDER_WORKBENCH"
    reglages(sc, sortie)
    sc.view_settings.view_transform = "Standard"
    s = sc.display.shading
    s.light = "STUDIO"
    s.color_type = "TEXTURE" if textures else "MATERIAL"
    s.show_cavity = True
    s.show_object_outline = False
    bpy.ops.render.render(write_still=True)


for ligne in open(sys.argv[sys.argv.index("--") + 1], encoding="utf-8"):
    num, sortie, chemin = ligne.rstrip("\n").split("\t", 2)
    print(f"PMA DEBUT {num}", flush=True)
    try:
        importer(chemin)
        rendre(sortie)
        print(f"PMA OK {num}", flush=True)
    except Exception as e:
        print(f"PMA KO {num} {str(e).strip().splitlines()[-1] if str(e).strip() else type(e).__name__}", flush=True)
