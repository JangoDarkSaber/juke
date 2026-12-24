"""Builds the browser jump lab into browser/out/index.html as one file."""
import os, re
os.chdir(os.path.dirname(os.path.abspath(__file__)))
p=open('page.html').read()
cut=lambda f:re.sub(r"if \(typeof module !== 'undefined'\).*\n?","",open(f).read())
for k,v in(('/*VOLLEY*/',cut('volley.js')),('/*CHECKS*/',cut('checks.js')),('/*PLAYER*/',open('../game/player.vol').read())):
    assert '</script' not in v; p=p.replace(k,v)
os.makedirs('out',exist_ok=True); open('out/index.html','w').write(p); print(len(p))
