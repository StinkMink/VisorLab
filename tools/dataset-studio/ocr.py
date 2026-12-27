"""Local Tesseract OCR and conservative hero-name matching."""
import io, os, shutil, subprocess, tempfile, difflib, re, unicodedata, sys
from pathlib import Path
from PIL import Image, ImageChops

def norm(s):
 return re.sub('[^A-Z0-9]','',unicodedata.normalize('NFKD',s).encode('ascii','ignore').decode().upper())

def roster():
 return [s.strip() for s in (Path(getattr(sys,'_MEIPASS',Path(__file__).parent))/'heroes.txt').read_text(encoding='utf-8').splitlines() if s.strip()]

def executable():
 p=shutil.which('tesseract')
 if p:return p
 p=Path(os.environ.get('ProgramFiles',r'C:\Program Files'))/'Tesseract-OCR'/'tesseract.exe'
 return str(p) if p.exists() else None

def read_name(im, rect, exe):
 w,h=im.size; box=tuple(round(v*s) for v,s in zip(rect,(w,h,w,h)))
 crop=im.crop(box).convert('RGB'); r,g,b=crop.split()
 gray=ImageChops.darker(ImageChops.darker(r,g),b).point(lambda x:0 if x>165 else 255)
 gray=gray.resize((gray.width*3,gray.height*3),Image.Resampling.LANCZOS)
 with tempfile.TemporaryDirectory() as d:
  p=Path(d)/'name.png'; gray.save(p)
  result=subprocess.run([exe,str(p),'stdout','--psm','7','-l','eng'],capture_output=True,text=True,timeout=15,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
  if result.returncode:raise RuntimeError(result.stderr.strip() or 'Tesseract failed')
  return result.stdout.strip()

def match(raw):
 key=norm(raw); names=roster()
 if not key:return '',0
 scores=sorted(((difflib.SequenceMatcher(None,key,norm(n)).ratio(),n) for n in names),reverse=True)
 score,name=scores[0]; gap=score-(scores[1][0] if len(scores)>1 else 0)
 return (name if score>=.78 and gap>=.08 else ''),round(score*100)

def recognize(im, row, first, exe):
 x1,y1,x2,y2=row; width=x2-x1
 rect=(x1+width*.12,y1,x1+width*.42,y2)
 if first: rect=(.61,.33,.69,.38)
 raw=read_name(im,rect,exe); label,score=match(raw)
 return label,raw,score
