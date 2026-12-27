import tkinter as tk
from tkinter import ttk, filedialog, messagebox
from PIL import Image, ImageTk
import json, pathlib, hashlib, zipfile, io, re
import ocr

class Studio:
 def __init__(self, root):
  self.root=root; root.title('Visor Dataset Studio 0.2'); root.geometry('1050x720')
  self.samples=[]; self.idx=0; self.images=[]; self.profile=None; self.photo=None; self.full=None
  bar=ttk.Frame(root); bar.pack(fill='x',padx=8,pady=8)
  for title,fn in [('Load profile',self.load_profile),('Import screenshots',self.import_images),('Open project',self.open_project),('Save project',self.save_project),('Export database',self.export),('Auto-name',self.auto_name)]:
   ttk.Button(bar,text=title,command=fn).pack(side='left',padx=3)
  self.status=tk.StringVar(value='Load a Visor profile, then import screenshots.'); ttk.Label(root,textvariable=self.status).pack(fill='x',padx=10)
  self.canvas=tk.Canvas(root,bg='#202124',height=380); self.canvas.pack(fill='both',expand=True,padx=8,pady=8)
  self.canvas.bind('<Configure>',lambda e:self.show())
  panel=ttk.Frame(root); panel.pack(fill='x',padx=8,pady=5)
  self.detail=ttk.Label(panel); self.detail.pack(side='left',padx=8)
  self.label=tk.StringVar(); ttk.Label(panel,text='Hero name:').pack(side='left')
  self.entry=ttk.Entry(panel,textvariable=self.label,width=25); self.entry.pack(side='left',padx=5)
  ttk.Button(panel,text='Save label',command=self.label_save).pack(side='left')
  ttk.Button(panel,text='Skip / unknown',command=self.skip).pack(side='left',padx=4)
  nav=ttk.Frame(root); nav.pack(fill='x',padx=8,pady=8)
  ttk.Button(nav,text='Previous',command=lambda:self.move(-1)).pack(side='left')
  ttk.Button(nav,text='Next',command=lambda:self.move(1)).pack(side='left',padx=5)
  ttk.Label(nav,text='Enter a hero name from the scoreboard; first row may show a player name.').pack(side='left',padx=10)
  self.entry.bind('<Return>',lambda e:self.label_save())
 def load_profile(self):
  p=filedialog.askopenfilename(filetypes=[('JSON','*.json')])
  if not p:return
  try:
   data=json.loads(pathlib.Path(p).read_text(encoding='utf-8-sig')); rows=[]
   for team in ['Friendly','Enemy']:
    for n in range(1,6):
     matches=[r for r in data['regions'] if re.fullmatch(r'\s*'+team+r'\s*'+str(n)+r'\s*',r['name'],re.I)]
     if len(matches)!=1:raise ValueError(f'Expected exactly one {team} {n} row')
     rect=matches[0]['rect']
     if len(rect)!=4 or not(0<=rect[0]<rect[2]<=1 and 0<=rect[1]<rect[3]<=1):raise ValueError('Invalid row bounds')
     rows.append((team,n,rect))
   self.profile=rows; self.status.set('Profile loaded. Import screenshots.')
  except Exception as e:messagebox.showerror('Profile error',str(e))
 def import_images(self):
  if not self.profile:messagebox.showwarning('Profile','Load the profile first.');return
  files=filedialog.askopenfilenames(filetypes=[('Images','*.jpg *.jpeg *.png')])
  if not files:return
  if self.samples and not messagebox.askyesno('Replace project?','Import replaces current samples. Continue?'):return
  samples=[]
  try:
   for f in files:
    with Image.open(f) as im:
     im=im.convert('RGB'); w,h=im.size
     for team,n,r in self.profile:
      x1,y1,x2,y2=[round(v*s) for v,s in zip(r,(w,h,w,h))]
      rw=x2-x1; box=(x1+round(rw*.035),y1,x1+round(rw*.115),y2)
      crop=im.crop(box); b=io.BytesIO(); crop.save(b,format='PNG')
      samples.append(dict(source=pathlib.Path(f).name,team=team,slot=n,label='',png=b.getvalue(),source_path=str(pathlib.Path(f).resolve()),row=r))
   self.samples=samples; self.idx=0; self.show()
   if messagebox.askyesno('Automatic naming','Run local OCR on these screenshots now?'):self.auto_name()
  except Exception as e:messagebox.showerror('Import error',str(e))
 def show(self):
  self.canvas.delete('all')
  if not self.samples:return
  s=self.samples[self.idx]; im=Image.open(io.BytesIO(s['png'])); cw=max(100,self.canvas.winfo_width()); ch=max(100,self.canvas.winfo_height()); scale=min((cw-20)/im.width,(ch-20)/im.height,6)
  im=im.resize((max(1,round(im.width*scale)),max(1,round(im.height*scale))),Image.Resampling.NEAREST)
  self.photo=ImageTk.PhotoImage(im); self.canvas.create_image(cw/2,ch/2,image=self.photo)
  self.label.set(s['label']); self.detail.config(text=f"{self.idx+1}/{len(self.samples)}  {s['team']} {s['slot']}  |  {s['source']}")
  self.status.set(f"{sum(bool(s['label']) for s in self.samples)} labeled / {len(self.samples)} crops. OCR: {s.get('ocr_raw','')} | similarity: {s.get('ocr_score','—')} | {s.get('review','manual')}")
 def auto_name(self):
  if not self.samples:return
  exe=ocr.executable()
  if not exe:
   messagebox.showwarning('OCR unavailable','Install Tesseract OCR with English language data, then restart Studio. See README. Manual labeling remains available.');return
  if not any(s.get('source_path') and s.get('row') for s in self.samples):
   messagebox.showwarning('Source images','Reimport screenshots to enable OCR for older projects.');return
  if not messagebox.askyesno('Auto-name','Read unlabeled crops only? Existing labels will be kept. The first friendly slot uses the right-hand hero panel, which may be a different selected hero; verify it manually.'):return
  count=0; errors=[]; cache={}
  try:
   for i,s in enumerate(self.samples):
    if s['label']:continue
    if not s.get('source_path') or not s.get('row'):continue
    self.status.set(f'Reading {i+1}/{len(self.samples)} — please wait');self.root.update_idletasks()
    try:
     path=s['source_path']
     if path not in cache:
      with Image.open(path) as im:cache[path]=im.convert('RGB')
     label,raw,score=ocr.recognize(cache[path],s['row'],s['team']=='Friendly' and s['slot']==1,exe)
     s['ocr_raw']=raw;s['ocr_score']=score;s['label']=label
     s['review']='check panel' if s['team']=='Friendly' and s['slot']==1 else ('suggested' if label else 'needs review')
     count+=bool(label)
    except Exception as e:
     s['review']='OCR error';errors.append(str(e))
  finally:
   for im in cache.values():im.close()
   self.show()
  messagebox.showinfo('OCR finished',f'{count} new suggested labels. Review before exporting. {len(errors)} errors.'+(f'\nFirst error: {errors[0]}' if errors else ''))
 def move(self,d):
  if self.samples:self.idx=max(0,min(len(self.samples)-1,self.idx+d));self.show()
 def label_save(self):
  if not self.samples:return
  self.samples[self.idx]['label']=self.label.get().strip();self.samples[self.idx]['review']='manual';self.move(1)
 def skip(self):
  if self.samples:self.samples[self.idx]['label']='';self.move(1)
 def write(self,p,export=False):
  records=[]
  with zipfile.ZipFile(p,'w',zipfile.ZIP_DEFLATED) as z:
   for i,s in enumerate(self.samples):
    if export and not s['label']:continue
    name=f'portraits/{i:05d}.png'; z.writestr(name,s['png']); records.append({k:v for k,v in s.items() if k!='png'}|{'image':name,'sha256':hashlib.sha256(s['png']).hexdigest()})
   z.writestr('manifest.json',json.dumps({'format_version':1,'database_version':'0.1.0','samples':records},indent=2))
 def save_project(self):
  if not self.samples:return
  p=filedialog.asksaveasfilename(defaultextension='.zip',filetypes=[('Studio project','*.zip')])
  if p:self.write(p);self.status.set('Project saved.')
 def export(self):
  if not any(s['label'] for s in self.samples):messagebox.showwarning('Export','Label at least one crop first.');return
  p=filedialog.asksaveasfilename(defaultextension='.zip',filetypes=[('Database archive','*.zip')])
  if p:self.write(p,True);self.status.set('Exported labeled samples only.')
 def open_project(self):
  p=filedialog.askopenfilename(filetypes=[('Studio project','*.zip')])
  if not p:return
  try:
   with zipfile.ZipFile(p) as z:
    m=json.loads(z.read('manifest.json')); assert m['format_version']==1
    samples=[{k:v for k,v in s.items() if k not in ('image','sha256')}|{'png':z.read(s['image'])} for s in m['samples']]
   self.samples=samples;self.idx=0;self.show()
  except Exception as e:messagebox.showerror('Project error',str(e))

if __name__=='__main__':
 root=tk.Tk(); Studio(root); root.mainloop()
