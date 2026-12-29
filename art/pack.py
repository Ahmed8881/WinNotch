"""Puts the rendered poses side by side. Run: python pack.py <renders> <out folder>"""
import os, sys
from PIL import Image
src, out = sys.argv[1:3]; HEIGHT = 144
ORDER = [f'open{t}' for t in range(-4, 5)] + [f'closed{t}' for t in (-4, -2, 0, 2, 4)] + ['happy', 'surprised', 'worried']
os.makedirs(out, exist_ok=True)
for kind in 'bear cat dog bunny fox panda penguin'.split():
    poses = [Image.open(os.path.join(src, f'{kind}_{name}.png')).convert('RGBA') for name in ORDER]
    boxes = [p.getchannel('A').point(lambda a: 255 if a > 24 else 0).getbbox() for p in poses]
    top, bottom = min(b[1] for b in boxes), max(b[3] for b in boxes)
    middle = poses[0].width / 2; half = max(max(middle - b[0], b[2] - middle) for b in boxes)
    width = round(half * 2 * HEIGHT / (bottom - top)); row = Image.new('RGBA', (width * len(poses), HEIGHT))
    for i, pose in enumerate(poses):
        row.paste(pose.resize((width, HEIGHT), Image.LANCZOS, (middle - half, top, middle + half, bottom)), (i * width, 0))
    path = os.path.join(out, f'{kind}.png')
    row.quantize(256, Image.Quantize.FASTOCTREE).save(path, optimize=True) if '--small' in sys.argv else row.save(path, optimize=True)
    print(kind, row.size, os.path.getsize(path) // 1024, 'KB')
