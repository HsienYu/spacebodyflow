"""Offline room-space measurements from sensing/runs/*/joints.csv."""
import argparse
import csv
import math
import statistics
from pathlib import Path


def window(text):
    a,b=map(float,text.split('..'))
    if not 0<=a<b: raise ValueError('window must be start..end seconds')
    return a,b


def read_joints(path):
    frames={}
    with Path(path).open(newline='',encoding='utf-8') as file:
        for row in csv.DictReader(file):
            n=int(row['frame']); t=int(row['t_capture_ns'])
            record=frames.setdefault(n,{'t':t,'joints':{}})
            record['joints'][row['name']]=tuple(float(row[k]) for k in ('x','y','z'))
    if not frames: raise ValueError('CSV has no joints')
    return list(frames.values())


def distance(a,b): return math.dist(a,b)

def std(values): return statistics.pstdev(values) if len(values)>=2 else None

def jitter(points):
    if len(points)<2: return None
    return math.sqrt(sum(std([p[i] for p in points])**2 for i in range(3)))


def select(rows,period):
    first=rows[0]['t']; a,b=period
    return [r for r in rows if a<=(r['t']-first)/1e9<=b]


def bone_variation(rows,left,right):
    lengths=[distance(r['joints'][left],r['joints'][right]) for r in rows if left in r['joints'] and right in r['joints']]
    return std(lengths)


def mark_errors(rows,marks_path):
    output=[]
    with Path(marks_path).open(newline='',encoding='utf-8') as file:
        for mark in csv.DictReader(file):
            selected=select(rows,(float(mark['start_s']),float(mark['end_s'])))
            x,z=float(mark['x']),float(mark['z'])
            values=[]
            for row in selected:
                joints=row['joints']
                if 'left_ankle' in joints and 'right_ankle' in joints:
                    a,b=joints['left_ankle'],joints['right_ankle']
                    px,pz=(a[0]+b[0])/2,(a[2]+b[2])/2
                elif 'pelvis' in joints: px,_,pz=joints['pelvis']
                else: continue
                values.append(math.hypot(px-x,pz-z))
            output.append((mark['mark'],statistics.median(values) if values else None))
    return output


def status(value,budget): return 'N/A' if value is None else f'{value:.4f} m {"PASS" if value<=budget else "FAIL"}'


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('csv',type=Path)
    parser.add_argument('--static-window',required=True)
    parser.add_argument('--move-window',required=True)
    parser.add_argument('--marks',type=Path)
    args=parser.parse_args(); rows=read_joints(args.csv)
    static=select(rows,window(args.static_window)); move=select(rows,window(args.move_window))
    for name in ('left_wrist','right_wrist','left_hip','right_hip'):
        print(f'{name} 3D jitter: {status(jitter([r["joints"][name] for r in static if name in r["joints"]]),.03)}')
    for name,a,b in [('left forearm','left_elbow','left_wrist'),('right forearm','right_elbow','right_wrist'),('left shin','left_knee','left_ankle'),('right shin','right_knee','right_ankle')]:
        print(f'{name} length SD: {status(bone_variation(move,a,b),.03)}')
    if args.marks:
        for mark,value in mark_errors(rows,args.marks): print(f'mark {mark} horizontal error: {status(value,.10)}')

if __name__=='__main__': main()
