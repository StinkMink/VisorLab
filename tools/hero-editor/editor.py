import json, zipfile, pathlib, tkinter as tk
from tkinter import ttk, filedialog, messagebox

FIELDS = ['ultimate_name','ultimate_cost','passive_charge_per_second','role','notes','source_url','patch']
NUMERIC = {'ultimate_cost','passive_charge_per_second'}
PILOTS = {'D.Va':'D.VA (Pilot)', 'D.Mon':'D.MON (Pilot)'}

def split_pilots(heroes):
 """Migrate legacy nested mech/pilot records without overwriting existing pilot edits."""
 for main,pilot in PILOTS.items():
  key=next((k for k in heroes if k.casefold()==main.casefold()),None)
  if key is None: continue
  d=heroes[key]; ults=d.get('ultimates',[])
  if len(ults)<2: continue
  if pilot not in heroes:
   u=ults[1]; p={f:d.get(f) for f in FIELDS}
   p.update(ultimate_name=u.get('name'),ultimate_cost=u.get('cost'),notes='Pilot state: '+str(u.get('name') or 'Call Mech')+'.',ultimates=[dict(u)])
   heroes[pilot]=p
  d['ultimates']=[ults[0]]
  if 'Additional wiki entries:' in (d.get('notes') or ''):
   d['notes']=d['notes'].split(' Additional wiki entries:')[0]
 return heroes

class Editor:
 def __init__(self, root):
  self.root=root; root.title('Visor Hero Database Editor 0.1.2'); root.geometry('850x570')
  self.data={}; self.version='0.1.0'; self.current=None
  bar=ttk.Frame(root); bar.pack(fill='x',padx=8,pady=8)
  for text,fn in [('Import portrait ZIP',self.import_zip),('Open metadata',self.open),('Save metadata',self.save)]:
   ttk.Button(bar,text=text,command=fn).pack(side='left',padx=4)
  ttk.Label(bar,text='Database version:').pack(side='left',padx=8)
  self.ver=tk.StringVar(value=self.version); ttk.Entry(bar,textvariable=self.ver,width=12).pack(side='left')
  body=ttk.Frame(root); body.pack(fill='both',expand=True,padx=10,pady=8)
  self.list=tk.Listbox(body,width=24,exportselection=False); self.list.pack(side='left',fill='y'); self.list.bind('<<ListboxSelect>>',self.select)
  panel=ttk.Frame(body); panel.pack(side='left',fill='both',expand=True,padx=15)
  self.heading=ttk.Label(panel,text='Open metadata or import a portrait database ZIP.'); self.heading.pack(anchor='w',pady=8)
  self.vars={}
  for f in FIELDS:
   ttk.Label(panel,text=f.replace('_',' ').title()).pack(anchor='w'); v=tk.StringVar(); self.vars[f]=v; ttk.Entry(panel,textvariable=v).pack(fill='x',pady=(0,5))
  ttk.Button(panel,text='Apply changes to hero',command=self.apply).pack(anchor='w',pady=8)
  ttk.Label(root,text='Blank numeric fields mean unknown. Costs and rates must be verified against the relevant patch.').pack(anchor='w',padx=10,pady=8)
 def refresh(self):
  self.list.delete(0,'end')
  for name in sorted(self.data): self.list.insert('end',name)
  self.current=None
  for v in self.vars.values(): v.set('')
  self.heading.config(text='Select a hero or pilot state.')
 def import_zip(self):
  p=filedialog.askopenfilename(filetypes=[('ZIP','*.zip')])
  if not p:return
  try:
   with zipfile.ZipFile(p) as z:
    m=json.loads(z.read('manifest.json')); names={s['label'] for s in m['samples'] if s.get('label')}
   if not names:raise ValueError('No labeled samples in manifest.json')
   if self.data and not messagebox.askyesno('Replace','Replace current metadata?'):return
   self.data={n:{} for n in names}
   for main,pilot in PILOTS.items():
    if any(n.casefold()==main.casefold() for n in names): self.data.setdefault(pilot,{})
   self.ver.set(m.get('database_version','0.1.0')); self.refresh()
  except Exception as e:messagebox.showerror('Import failed',str(e))
 def select(self,event=None):
  sel=self.list.curselection()
  if not sel:return
  name=self.list.get(sel[0])
  if name==self.current:return
  if self.current and not self.apply():
   idx=list(sorted(self.data)).index(self.current); self.list.selection_clear(0,'end'); self.list.selection_set(idx); return
  self.current=name; self.heading.config(text=name)
  for f,v in self.vars.items():v.set('' if self.data[name].get(f) is None else str(self.data[name][f]))
 def apply(self):
  if not self.current:return True
  try:
   d={}
   for f,v in self.vars.items():
    s=v.get().strip()
    if f in NUMERIC and s:
     x=float(s)
     if not 0<=x<float('inf'):raise ValueError('Numeric values must be finite and nonnegative.')
     d[f]=x
    else:d[f]=s or None
   merged=dict(self.data[self.current]); merged.update(d)
   if 'ultimates' in merged and merged['ultimates']:
    merged['ultimates']=[dict(u) for u in merged['ultimates']]
    merged['ultimates'][0].update(name=d['ultimate_name'],cost=d['ultimate_cost'])
   self.data[self.current]=merged
   return True
  except ValueError as e:messagebox.showerror('Invalid value',str(e)); return False
 def open(self):
  p=filedialog.askopenfilename(filetypes=[('JSON','*.json')])
  if not p:return
  try:
   d=json.loads(pathlib.Path(p).read_text(encoding='utf-8-sig'))
   if d['format_version']!=1 or not isinstance(d['heroes'],dict):raise ValueError('Unsupported metadata format')
   self.data=split_pilots(d['heroes']); self.ver.set(d['database_version']); self.refresh()
  except Exception as e:messagebox.showerror('Open failed',str(e))
 def save(self):
  if not self.apply():return
  p=filedialog.asksaveasfilename(defaultextension='.json',filetypes=[('JSON','*.json')])
  if not p:return
  try:pathlib.Path(p).write_text(json.dumps({'format_version':1,'database_version':self.ver.get(),'heroes':self.data},ensure_ascii=False,indent=2,allow_nan=False),encoding='utf-8')
  except Exception as e:messagebox.showerror('Save failed',str(e))
if __name__=='__main__':
 root=tk.Tk(); Editor(root); root.mainloop()
