"""Camera-independent calibration, pairing, fusion, and pose-stream v0."""
import json
import math
import socket
import time
from collections import deque
from pathlib import Path

import cv2
import numpy as np

NAMES = {0:'nose',2:'left_eye',5:'right_eye',7:'left_ear',8:'right_ear',11:'left_shoulder',12:'right_shoulder',13:'left_elbow',14:'right_elbow',15:'left_wrist',16:'right_wrist',23:'left_hip',24:'right_hip',25:'left_knee',26:'right_knee',27:'left_ankle',28:'right_ankle'}
JOINT_NAMES = set(NAMES.values()) | {'pelvis','neck','head'}


def select_camera(devices, requested):
    by_id = [d for d in devices if d['id'] == requested]
    matches = by_id or [d for d in devices if d['name'] == requested]
    if not matches:
        raise ValueError(f"camera {requested!r} not found; available: " + ', '.join(f"{d['name']} ({d['id']})" for d in devices))
    if len(matches) > 1:
        raise ValueError(f"ambiguous camera {requested!r}: " + ', '.join(f"{d['name']} ({d['id']})" for d in matches))
    return matches[0]


def _check_marks(marks):
    m = np.asarray(marks, dtype=float)
    if m.ndim != 2 or m.shape[1] != 3 or len(m) < 4 or not np.isfinite(m).all():
        raise ValueError('at least 4 finite x,y,z marks are required')
    if np.max(np.abs(m)) > 1000:
        raise ValueError('mark coordinate exceeds 1000 m')
    if len(np.unique(m, axis=0)) != len(m):
        raise ValueError('duplicate marks')
    floor = m[np.abs(m[:,1]) < 1e-6][:,[0,2]]
    if len(floor) < 4:
        raise ValueError('at least 4 floor marks are required')
    if np.linalg.matrix_rank(floor - floor.mean(axis=0), tol=1e-5) < 2:
        raise ValueError('collinear floor marks')
    if np.linalg.norm(m[0]) > 1e-6:
        raise ValueError('mark 0 must be the room origin')
    return m


def load_marks(path):
    try:
        data = json.loads(Path(path).read_text(encoding='utf-8'))
        marks = data['marks']
        return _check_marks([[float(p[k]) for k in ('x','y','z')] for p in marks])
    except (OSError, json.JSONDecodeError, KeyError, TypeError, ValueError) as exc:
        raise ValueError(f'malformed marks file {path}: {exc}') from exc


def _estimate_focal(marks, pixels, size):
    floor = np.where(np.abs(marks[:,1]) < 1e-6)[0]
    if len(floor) < 4: return None
    w,h = size
    H, _ = cv2.findHomography(marks[floor][:,[0,2]], pixels[floor] - [w/2,h/2], method=0)
    if H is None: return None
    a,b,c = H[:,0],H[:,1],H[:,2]
    lhs = np.array([a[0]*b[0]+a[1]*b[1], a[0]**2+a[1]**2-b[0]**2-b[1]**2])
    rhs = -np.array([a[2]*b[2], a[2]**2-b[2]**2])
    if np.dot(lhs,lhs) < 1e-15: return None
    inv_f2 = float(np.dot(lhs,rhs)/np.dot(lhs,lhs))
    if inv_f2 <= 0: return None
    f=1/math.sqrt(inv_f2)
    fov=math.degrees(2*math.atan(w/(2*f)))
    return f if 20 <= fov <= 150 else None


def calibrate(marks, clicks, image_size, fov_degrees=60., estimate_fov=True):
    m=_check_marks(marks)
    p=np.asarray(clicks,dtype=float)
    if p.shape != (len(m),2): raise ValueError('click count does not match marks file')
    if not np.isfinite(p).all() or len(np.unique(p,axis=0)) != len(p):
        raise ValueError('invalid or duplicate clicks')
    w,h=image_size
    if w<=0 or h<=0 or not 1<fov_degrees<179: raise ValueError('invalid image size or field of view')
    f=_estimate_focal(m,p,image_size) if estimate_fov else None
    if f is None: f=w/(2*math.tan(math.radians(fov_degrees)/2))
    K=np.array([[f,0,w/2],[0,f,h/2],[0,0,1.]],float)
    # A non-planar point lets ITERATIVE constrain pose beyond the floor homography.
    if np.linalg.matrix_rank(m-m.mean(axis=0)) == 3:
        ok,rvec,tvec=cv2.solvePnP(m,p,K,None,flags=cv2.SOLVEPNP_EPNP)
        if ok:
            ok,rvec,tvec=cv2.solvePnP(m,p,K,None,rvec,tvec,True,flags=cv2.SOLVEPNP_ITERATIVE)
    else:
        ok,rvec,tvec=cv2.solvePnP(m,p,K,None,flags=cv2.SOLVEPNP_ITERATIVE)
    if not ok: raise ValueError('camera pose estimation failed')
    R,_=cv2.Rodrigues(rvec)
    predicted,_=cv2.projectPoints(m,rvec,tvec,K,None)
    errors=np.linalg.norm(predicted.reshape(-1,2)-p,axis=1)
    return {'v':1,'image_size':[int(w),int(h)],'intrinsics':K.tolist(),
            'rotation':R.tolist(),'translation':tvec.reshape(3).tolist(),
            'reprojected_points_px':predicted.reshape(-1,2).tolist(),
            'reprojection_errors_px':errors.tolist(),
            'rms_px':float(np.sqrt(np.mean(errors**2))), 'worst_mark':int(np.argmax(errors)),
            'fov_used_degrees':float(math.degrees(2*math.atan(w/(2*f)))),
            'fov_estimated':_estimate_focal(m,p,image_size) is not None if estimate_fov else False}


def load_calibration(path, device=None, image_size=None):
    try: d=json.loads(Path(path).read_text(encoding='utf-8'))
    except (OSError,json.JSONDecodeError) as exc: raise ValueError(f'malformed calibration file {path}: {exc}') from exc
    if not isinstance(d,dict): raise ValueError(f'malformed calibration file {path}: expected object')
    if d.get('v') != 1: raise ValueError(f"unsupported calibration version {d.get('v')}")
    try:
        K=np.asarray(d['intrinsics'],float); R=np.asarray(d['rotation'],float); t=np.asarray(d['translation'],float)
        assert K.shape==(3,3) and R.shape==(3,3) and t.shape==(3,)
        assert np.isfinite(K).all() and np.isfinite(R).all() and np.isfinite(t).all()
        assert K[0,0]>0 and K[1,1]>0 and abs(np.linalg.det(R)-1)<.01
        assert len(d['image_size'])==2 and all(x>0 for x in d['image_size'])
        assert d['camera_name'] and d['camera_id']
        assert len(d['reprojection_errors_px'])>=4
    except (KeyError,TypeError,AssertionError,ValueError) as exc:
        raise ValueError(f'malformed calibration file {path}: invalid geometry or metadata') from exc
    if device and d['camera_id'] != device['id']: raise ValueError('calibration camera uniqueID differs from opened camera')
    if image_size and list(image_size)!=d['image_size']: raise ValueError('calibration image size differs from current camera; recalibrate')
    return d


class Pairer:
    def __init__(self,tolerance_ns=17_000_000):
        self.tolerance_ns=tolerance_ns; self.a=deque(); self.b=deque(); self.dropped_a=0; self.dropped_b=0
    def push(self,side,frame):
        mine=self.a if side=='a' else self.b
        other=self.b if side=='a' else self.a
        mine.append(frame)
        result=[]
        if other:
            index=min(range(len(other)),key=lambda i:abs(other[i][0]-frame[0]))
            if abs(other[index][0]-frame[0])<=self.tolerance_ns:
                for _ in range(index):
                    other.popleft()
                    if side=='a': self.dropped_b+=1
                    else: self.dropped_a+=1
                matched=other.popleft()
                # Expire older frames from the same camera. A later arrival
                # cannot be a closer match to them once this pair is emitted.
                while len(mine)>1:
                    mine.popleft()
                    if side=='a': self.dropped_a+=1
                    else: self.dropped_b+=1
                mine.pop()
                aa,bb=(frame,matched) if side=='a' else (matched,frame)
                result.append((aa,bb,abs(aa[0]-bb[0])))
        if not result:
            for q,label in ((self.a,'a'),(self.b,'b')):
                while q and frame[0]-q[0][0]>self.tolerance_ns:
                    q.popleft()
                    if label=='a': self.dropped_a+=1
                    else: self.dropped_b+=1
        for q,label in ((self.a,'a'),(self.b,'b')):
            while len(q)>3:
                q.popleft()
                if label=='a': self.dropped_a+=1
                else: self.dropped_b+=1
        return result


def camera_center(R,t): return -np.asarray(R).T @ np.asarray(t)

def ray(pixel,K,R,t):
    d=np.linalg.inv(np.asarray(K)) @ np.array([*pixel,1.])
    d=np.asarray(R).T @ d
    d=d/np.linalg.norm(d)
    return camera_center(R,t),d


def triangulate(ua,ub,K,Ra,ta,Rb,tb,max_residual_px=8.,min_baseline_m=.05):
    return triangulate_two(ua,ub,K,Ra,ta,K,Rb,tb,max_residual_px,min_baseline_m)


class JointTracker:
    def __init__(self,Ka,pose_a,pose_b,Kb=None):
        self.Ka=np.asarray(Ka); self.Kb=np.asarray(Kb) if Kb is not None else self.Ka
        self.a=pose_a; self.b=pose_b; self.last={}
    def update(self,name,ua,confa,ub,confb,t_ns):
        point=None; confidence=0.
        if ua is not None and ub is not None:
            point=triangulate(ua,ub,self.Ka,*self.a,*self.b) if np.allclose(self.Ka,self.Kb) else triangulate_two(ua,ub,self.Ka,*self.a,self.Kb,*self.b)
            if point is not None:
                self.last[name]=(point,t_ns)
                confidence=min(confa,confb)
        if point is None and (ua is None) != (ub is None) and name in self.last:
            previous,at=self.last[name]
            if 0<=t_ns-at<=500_000_000:
                if ua is not None: K,R,t,uv,conf=self.Ka,*self.a,ua,confa
                elif ub is not None: K,R,t,uv,conf=self.Kb,*self.b,ub,confb
                else: return None
                center,d=ray(uv,K,R,t)
                point=center+d*np.linalg.norm(previous-center)
                confidence=.5*conf
        if point is None: return None
        return dict(name=name,x=float(point[0]),y=float(point[1]),z=float(point[2]),conf=float(np.clip(confidence,0,1)))


def triangulate_two(ua,ub,Ka,Ra,ta,Kb,Rb,tb,max_residual_px=8.,min_baseline_m=.05):
    ca=camera_center(Ra,ta); cb=camera_center(Rb,tb)
    if np.linalg.norm(ca-cb)<min_baseline_m: raise ValueError('camera baseline too small')
    Pa=np.asarray(Ka)@np.column_stack((Ra,ta)); Pb=np.asarray(Kb)@np.column_stack((Rb,tb))
    ua=np.asarray(ua); ub=np.asarray(ub)
    A=np.stack((ua[0]*Pa[2]-Pa[0],ua[1]*Pa[2]-Pa[1],ub[0]*Pb[2]-Pb[0],ub[1]*Pb[2]-Pb[1]))
    _,_,vh=np.linalg.svd(A)
    if abs(vh[-1,3])<1e-9: return None
    p=vh[-1,:3]/vh[-1,3]
    for K,R,t,u in ((Ka,Ra,ta,ua),(Kb,Rb,tb,ub)):
        q=np.asarray(R)@p+np.asarray(t)
        if q[2]<=0: return None
        projected=np.asarray(K)@q
        if np.linalg.norm(projected[:2]/projected[2]-u)>max_residual_px: return None
    return p


def validate_message(msg):
    if msg.get('v')!=0 or msg.get('space')!='room' or msg.get('source')!='mediapipe-stereo': raise ValueError('invalid pose stream header')
    if not isinstance(msg.get('frame'),int) or msg['frame']<0: raise ValueError('invalid frame counter')
    if not isinstance(msg.get('t_capture_ns'),int) or not isinstance(msg.get('t_send_ns'),int) or msg['t_send_ns']<msg['t_capture_ns']: raise ValueError('invalid timestamps')
    for j in msg.get('joints',[]):
        if j.get('name') not in JOINT_NAMES: raise ValueError('invalid joint name')
        if any(not isinstance(j.get(k),(float,int)) or not math.isfinite(j[k]) for k in ('x','y','z','conf')) or not 0<=j['conf']<=1: raise ValueError('invalid joint coordinates or confidence')
    return True


class PoseSender:
    def __init__(self,target): self.target=target; self.socket=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); self.frame=0
    def send(self,capture_ns,joints):
        msg=dict(v=0,source='mediapipe-stereo',frame=self.frame,t_capture_ns=int(capture_ns),t_send_ns=time.monotonic_ns(),space='room',joints=joints)
        validate_message(msg)
        self.socket.sendto(json.dumps(msg,separators=(',',':')).encode(),self.target)
        self.frame+=1
        return msg
    def close(self): self.socket.close()
