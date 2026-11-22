"""Camera-independent calibration, pairing, fusion, and pose streams."""
import json
import math
import os
import socket
import struct
import sys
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


def calibrate(marks, clicks, image_size, fov_degrees=60., estimate_fov=True, K=None, dist=None):
    m=_check_marks(marks)
    p=np.asarray(clicks,dtype=float)
    if p.shape != (len(m),2): raise ValueError('click count does not match marks file')
    if not np.isfinite(p).all() or len(np.unique(p,axis=0)) != len(p):
        raise ValueError('invalid or duplicate clicks')
    w,h=image_size
    if w<=0 or h<=0 or not 1<fov_degrees<179: raise ValueError('invalid image size or field of view')
    d=_distortion(dist)
    if K is not None:
        # A measured lens: work in the ideal pinhole image of that lens.
        K=np.asarray(K,float)
        if K.shape!=(3,3) or not np.isfinite(K).all() or K[0,0]<=0 or K[1,1]<=0: raise ValueError('invalid lens intrinsics')
        raw=p; p=undistort_pixels(p,K,d); f=float(K[0,0]); estimate_fov=False
        if not np.isfinite(p).all():
            bad=[int(i) for i in np.flatnonzero(~np.isfinite(p).all(1))]
            raise ValueError(f'clicks {bad} are outside the measured lens model; move those marks away from the image edge or redo the lens step')
    else:
        raw=p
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
    # Errors in the camera's own image, where the marks were clicked.
    predicted,_=cv2.projectPoints(m,rvec,tvec,K,d if d.size else None)
    errors=np.linalg.norm(predicted.reshape(-1,2)-raw,axis=1)
    return {'v':1,'image_size':[int(w),int(h)],'intrinsics':K.tolist(),
            'rotation':R.tolist(),'translation':tvec.reshape(3).tolist(),
            'reprojected_points_px':predicted.reshape(-1,2).tolist(),
            'reprojection_errors_px':errors.tolist(),
            'rms_px':float(np.sqrt(np.mean(errors**2))), 'worst_mark':int(np.argmax(errors)),
            'fov_used_degrees':float(math.degrees(2*math.atan(w/(2*f)))),
            'fov_estimated':_estimate_focal(m,p,image_size) is not None if estimate_fov else False,
            'distortion':d.tolist(),'lens':d.size>0}



def _distortion(dist):
    d=np.asarray([] if dist is None else dist,float).ravel()
    if d.size not in (0,4,5,8,12,14) or not np.isfinite(d).all() or (np.abs(d)>1e3).any():
        raise ValueError('invalid lens distortion coefficients')
    return d


def undistort_pixels(points, K, dist, tolerance_px=.5):
    """Pixel positions as an ideal pinhole camera with the same K would see them.

    Points the lens model cannot map back (beyond its valid radius OpenCV returns them
    unchanged) come back as NaN, checked by distorting the result again."""
    p=np.asarray(points,float).reshape(-1,2)
    d=_distortion(dist)
    if p.size==0 or d.size==0 or not d.any(): return p
    K=np.asarray(K,float)
    out=cv2.undistortPoints(p.reshape(-1,1,2),K,d,P=K,
                            criteria=(cv2.TERM_CRITERIA_COUNT|cv2.TERM_CRITERIA_EPS,50,1e-6)).reshape(-1,2)
    rays=np.column_stack(((out[:,0]-K[0,2])/K[0,0],(out[:,1]-K[1,2])/K[1,1],np.ones(len(out))))
    back,_=cv2.projectPoints(rays,np.zeros(3),np.zeros(3),K,d)
    bad=~np.isfinite(out).all(1) | (np.linalg.norm(back.reshape(-1,2)-p,axis=1)>tolerance_px)
    out[bad]=np.nan
    return out


def find_board(image, pattern):
    """Inner corners (N x 2 pixels, row-major) of a printed checkerboard, or None."""
    gray=image if image.ndim==2 else cv2.cvtColor(image,cv2.COLOR_BGR2GRAY)
    ok,corners=cv2.findChessboardCornersSB(gray,tuple(pattern),flags=cv2.CALIB_CB_NORMALIZE_IMAGE)
    if not ok or corners is None or len(corners)!=pattern[0]*pattern[1]: return None
    return corners.reshape(-1,2).astype(float)


def calibrate_lens(views, pattern, image_size, min_views=10):
    """Camera matrix and distortion (k1 k2 p1 p2 k3) from checkerboard corner views."""
    cols,rows=pattern; n=cols*rows
    w,h=image_size
    if w<=0 or h<=0: raise ValueError('invalid image size')
    if len(views)<min_views:
        raise ValueError(f'board found in {len(views)} views; need at least {min_views}')
    pts=[]
    for v in views:
        v=np.asarray(v,float)
        if v.shape!=(n,2) or not np.isfinite(v).all(): raise ValueError('malformed board corners')
        pts.append(v.reshape(-1,1,2).astype(np.float32))
    obj=np.array([[x,y,0.] for y in range(rows) for x in range(cols)],np.float32)
    rms,K,dist,_,_=cv2.calibrateCamera([obj]*len(pts),pts,(int(w),int(h)),None,None)
    if not np.isfinite(rms) or not np.isfinite(K).all() or not np.isfinite(dist).all():
        raise ValueError('lens calibration did not converge')
    cells=set()
    for v in pts:
        for x,y in v.reshape(-1,2):
            cells.add((min(7,int(8*x/w)),min(5,int(6*y/h))))
    return {'v':1,'image_size':[int(w),int(h)],'intrinsics':K.tolist(),'distortion':dist.ravel().tolist(),
            'rms_px':float(rms),'views':len(pts),'coverage_pct':round(100*len(cells)/48,1)}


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
    try: d['distortion']=_distortion(d.get('distortion',[])).tolist()
    except (TypeError,ValueError) as exc: raise ValueError(f'malformed calibration file {path}: invalid lens distortion') from exc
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
    def __init__(self,Ka,pose_a,pose_b,Kb=None,max_residual_px=8.):
        self.Ka=np.asarray(Ka); self.Kb=np.asarray(Kb) if Kb is not None else self.Ka
        self.max_residual_px=float(max_residual_px)
        self.a=pose_a; self.b=pose_b; self.last={}
    def update(self,name,ua,confa,ub,confb,t_ns):
        point=None; confidence=0.
        if ua is not None and ub is not None:
            point=triangulate_two(ua,ub,self.Ka,*self.a,self.Kb,*self.b,max_residual_px=self.max_residual_px)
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


class TrackingArea:
    """Convex floor polygon; margin is the Euclidean distance from its edge."""
    def __init__(self, vertices, margin=0.):
        if not math.isfinite(margin) or margin < 0: raise ValueError('area margin must be finite and nonnegative')
        self.vertices = vertices
        self.margin = margin

    @classmethod
    def from_marks(cls, marks, margin=0.):
        marks = np.asarray(marks, float)
        if marks.ndim != 2 or marks.shape[1] != 3 or not np.isfinite(marks).all():
            raise ValueError('floor marks must have finite x,y,z coordinates')
        points = sorted(set(map(tuple, marks[marks[:, 1] == 0][:, [0, 2]])))
        if len(points) < 3: raise ValueError('at least 3 distinct floor marks are required')
        def cross(o, a, b): return (a[0]-o[0])*(b[1]-o[1])-(a[1]-o[1])*(b[0]-o[0])
        lower = []
        for p in points:
            while len(lower) >= 2 and cross(lower[-2], lower[-1], p) <= 0: lower.pop()
            lower.append(p)
        upper = []
        for p in reversed(points):
            while len(upper) >= 2 and cross(upper[-2], upper[-1], p) <= 0: upper.pop()
            upper.append(p)
        hull = lower[:-1] + upper[:-1]
        if len(hull) < 3: raise ValueError('collinear floor marks')
        return cls(hull, margin)

    def signed_distance(self, point):
        x, z = point
        if not math.isfinite(x) or not math.isfinite(z): raise ValueError('floor point must be finite')
        distances = []
        inside = True
        for a, b in zip(self.vertices, self.vertices[1:] + self.vertices[:1]):
            edge = np.subtract(b, a); delta = np.subtract((x, z), a)
            cross = edge[0]*delta[1] - edge[1]*delta[0]
            inside &= cross >= -1e-9
            u = np.clip(np.dot(delta, edge) / np.dot(edge, edge), 0, 1)
            distances.append(float(np.linalg.norm(delta - u*edge)))
        d = min(distances) + self.margin
        return d if inside else self.margin - min(distances)

    def contains(self, point): return self.signed_distance(point) >= -1e-9


def _validate_view(view):
    if not isinstance(view, dict): raise ValueError('pose landmarks must be a mapping')
    for name, value in view.items():
        if name not in JOINT_NAMES or len(value) != 2: raise ValueError('invalid pose landmark')
        pixel, conf = value
        if np.asarray(pixel).shape != (2,) or not np.isfinite(pixel).all() or not math.isfinite(conf):
            raise ValueError('pose landmarks must be finite')
        if not 0 <= conf <= 1: raise ValueError('invalid pose confidence')


def _assignment(costs, threshold):
    """Exact maximum-cardinality, minimum-cost assignment for at most six poses."""
    rows = len(costs); cols = len(costs[0]) if rows else 0
    best = (1, float('inf'), ())
    def visit(i, used, pairs, total):
        nonlocal best
        if i == rows:
            key = (-len(pairs), total, tuple(pairs))
            if key < best: best = key
            return
        visit(i+1, used, pairs, total)
        for j in range(cols):
            if j not in used and math.isfinite(costs[i][j]) and costs[i][j] <= threshold:
                visit(i+1, used | {j}, pairs + [(i, j)], total + costs[i][j])
    visit(0, set(), [], 0.)
    return list(best[2])


def _epipolar_cost(a, b, Ka, pose_a, Kb, pose_b):
    Ra, ta = pose_a; Rb, tb = pose_b
    R = Rb @ Ra.T; t = tb - R @ ta
    tx = np.array([[0, -t[2], t[1]], [t[2], 0, -t[0]], [-t[1], t[0], 0.]])
    F = np.linalg.inv(Kb).T @ tx @ R @ np.linalg.inv(Ka)
    errors = []
    for name in a.keys() & b.keys():
        ua, ca = a[name]; ub, cb = b[name]
        if min(ca, cb) < .5: continue
        xa = np.array([*ua, 1.]); xb = np.array([*ub, 1.])
        lb = F @ xa; la = F.T @ xb
        if np.linalg.norm(lb[:2]) < 1e-12 or np.linalg.norm(la[:2]) < 1e-12: continue
        e = abs(xb @ lb) * .5 * (1/np.linalg.norm(lb[:2]) + 1/np.linalg.norm(la[:2]))
        errors.append(e)
    if len(errors) < 3: return float('inf')
    return float(np.median(errors))


def _ankles_near_floor(a, b, Ka, pose_a, Kb, pose_b, residual_px=20.):
    ankle_heights = []
    for name in ('left_ankle', 'right_ankle'):
        if name in a and name in b and min(a[name][1], b[name][1]) >= .5:
            point = triangulate_two(a[name][0], b[name][0], Ka, *pose_a, Kb, *pose_b,
                                    max_residual_px=residual_px)
            if point is not None: ankle_heights.append(point[1])
    return bool(ankle_heights) and -.25 <= float(np.median(ankle_heights)) <= .35


def check_tolerance(tolerance_px):
    """None (the 5 px default) or a test tolerance from 1 to 100 px."""
    if tolerance_px is None: return None
    t=float(tolerance_px)
    if not math.isfinite(t) or not 1 <= t <= 100: raise ValueError('calibration tolerance must be from 1 to 100 px')
    return t


def matching_threshold_px(calibration_rms_px=(0., 0.), override=None, tolerance_px=None):
    """Noise allowance plus combined calibration error, each capped at the tolerance
    (5 px by default, the warning level; higher only for quick tests with a poor calibration)."""
    cap = check_tolerance(tolerance_px) or 5.
    if len(calibration_rms_px) != 2 or any(not math.isfinite(r) or r < 0 for r in calibration_rms_px):
        raise ValueError('calibration RMS must contain two finite nonnegative values')
    if override is not None:
        # The CLI limits --match-threshold-px to 20 px; a tolerance-derived threshold can be higher.
        if not math.isfinite(override) or not 1 <= override <= 200:
            raise ValueError('match threshold must be from 1 to 200 px')
        return float(override)
    return 8. + 1.5 * math.hypot(*(min(r, cap) for r in calibration_rms_px))


def match_poses(views_a, views_b, Ka, pose_a, Kb, pose_b, threshold_px=None,
                calibration_rms_px=(0., 0.), diagnostics=None, track_predictions=None, residual_px=20.):
    """Global epipolar assignment with a per-pair rejection threshold."""
    threshold = matching_threshold_px(calibration_rms_px, threshold_px)
    for view in [*views_a, *views_b]: _validate_view(view)
    raw = [[_epipolar_cost(a, b, Ka, pose_a, Kb, pose_b) for b in views_b] for a in views_a]
    rows = [sum(cost <= threshold for cost in row) for row in raw]
    cols = [sum(row[j] <= threshold for row in raw) for j in range(len(views_b))]
    costs = [[cost if cost <= threshold else float('inf') for cost in row] for row in raw]
    for i, row in enumerate(costs):
        for j, cost in enumerate(row):
            if not math.isfinite(cost) or (rows[i] == 1 and cols[j] == 1): continue
            if track_predictions:
                if 'pelvis' not in views_a[i] or 'pelvis' not in views_b[j]:
                    costs[i][j] = float('inf')
                    continue
                point = triangulate_two(views_a[i]['pelvis'][0], views_b[j]['pelvis'][0],
                                        Ka, *pose_a, Kb, *pose_b, max_residual_px=residual_px)
                if point is None:
                    costs[i][j] = float('inf')
                else:
                    costs[i][j] += 120. * min(np.linalg.norm(point - prior) for prior in track_predictions)
            elif not _ankles_near_floor(views_a[i], views_b[j], Ka, pose_a, Kb, pose_b, residual_px):
                costs[i][j] = float('inf')
    if not track_predictions:
        # A floor-height check alone cannot resolve people whose candidate
        # pairs are all physically plausible; leave those ambiguous.
        ambiguous_rows = {i for i, row in enumerate(costs) if sum(math.isfinite(c) for c in row) > 1}
        ambiguous_cols = {j for j in range(len(views_b)) if sum(math.isfinite(row[j]) for row in costs) > 1}
        for i, row in enumerate(costs):
            for j in range(len(row)):
                if i in ambiguous_rows or j in ambiguous_cols: costs[i][j] = float('inf')
    pairs = _assignment(costs, float('inf'))
    if diagnostics is not None:
        diagnostics.update(threshold_px=threshold,
                           accepted_errors_px=[raw[i][j] for i, j in pairs],
                           refused_pairs=sum(bool(row) and min(row) > threshold and math.isfinite(min(row)) for row in raw))
    return pairs, [i for i in range(len(views_a)) if all(i != x for x, _ in pairs)], [j for j in range(len(views_b)) if all(j != y for _, y in pairs)]


def _joint_position(joints, name):
    j = next((j for j in joints if j['name'] == name), None)
    return np.array([j[k] for k in ('x', 'y', 'z')]) if j else None


def _floor_point(joints):
    left = _joint_position(joints, 'left_ankle'); right = _joint_position(joints, 'right_ankle')
    point = (left + right) / 2 if left is not None and right is not None else _joint_position(joints, 'pelvis')
    return point[[0, 2]] if point is not None else None


def _body_position(joints):
    pelvis = _joint_position(joints, 'pelvis')
    if pelvis is not None: return pelvis
    ankles = [_joint_position(joints, name) for name in ('left_ankle', 'right_ankle')]
    ankles = [ankle for ankle in ankles if ankle is not None]
    return np.mean(ankles, axis=0) if ankles else None


class MultiPersonTracker:
    """Associate detections across views, then to persistent 3D person tracks."""
    def __init__(self, Ka, pose_a, Kb, pose_b, area, mode='single', max_people=4,
                 calibration_rms_px=(0., 0.), match_threshold_px=None, tolerance_px=None):
        if mode not in ('single', 'multi'): raise ValueError('people must be single or multi')
        if not isinstance(max_people, int) or not 1 <= max_people <= 4: raise ValueError('max people must be 1 to 4')
        self.Ka, self.a, self.Kb, self.b = Ka, pose_a, Kb, pose_b
        self.area, self.mode, self.max_people = area, mode, max_people
        self.calibration_rms_px = calibration_rms_px
        self.tolerance_px = check_tolerance(tolerance_px)
        self.match_threshold_px = matching_threshold_px(calibration_rms_px, match_threshold_px, self.tolerance_px)
        # Per-joint reprojection limits grow with the tolerance; the defaults are unchanged.
        self.joint_residual_px = 8. if self.tolerance_px is None else max(8., 2 * self.tolerance_px)
        self.check_residual_px = 20. if self.tolerance_px is None else max(20., 2 * self.tolerance_px)
        self.tracks = {}; self.next_id = 0; self.id_switches = 0

    def _fuse(self, tracker, a, b, t_ns):
        joints = []
        for name in sorted(a.keys() | b.keys()):
            ua, ca = a.get(name, (None, 0)); ub, cb = b.get(name, (None, 0))
            joint = tracker.update(name, ua, ca, ub, cb, t_ns)
            if joint: joints.append(joint)
        return joints

    def process(self, views_a, views_b, t_ns):
        diagnostics = {}
        for ident, track in list(self.tracks.items()):
            if t_ns - track['seen'] > 1_000_000_000: del self.tracks[ident]
        predictions = [track['position3d'] + track['velocity'] * min(max(0, (t_ns-track['seen'])/1e9), .1)
                       for track in self.tracks.values()]
        pairs, unmatched_a, unmatched_b = match_poses(views_a, views_b, self.Ka, self.a, self.Kb, self.b,
                                                      self.match_threshold_px, diagnostics=diagnostics,
                                                      track_predictions=predictions,
                                                      residual_px=self.check_residual_px)
        detected = len(pairs) + len(unmatched_a) + len(unmatched_b)
        candidates = []
        for i, j in pairs:
            temp = JointTracker(self.Ka, self.a, self.b, self.Kb, self.joint_residual_px)
            joints = self._fuse(temp, views_a[i], views_b[j], t_ns)
            position = _floor_point(joints)
            pelvis = _body_position(joints)
            if position is not None and pelvis is not None: candidates.append((i, j, position, joints, pelvis))
        # Predict from the last two positions; a 3 m/s speed gate rejects teleports.
        track_ids = list(self.tracks)
        costs = []
        for ident in track_ids:
            track = self.tracks[ident]
            dt = max(0, (t_ns - track['seen']) / 1e9)
            predicted = track['position3d'] + track['velocity'] * dt
            row = []
            for item in candidates:
                if _joint_position(item[3], 'pelvis') is None:
                    observed = item[2]
                    distance = np.linalg.norm(observed - track['position'])
                    predicted_distance = np.linalg.norm(observed - predicted[[0, 2]])
                else:
                    observed = item[4]
                    delta = observed - track['position3d']
                    horizontal = np.linalg.norm(delta[[0, 2]])
                    vertical = abs(delta[1])
                    distance = horizontal if horizontal <= 3*max(dt, .033) + .06 and vertical <= 11*max(dt, .033) + .1 else float('inf')
                    predicted_distance = np.linalg.norm(observed - predicted)
                row.append(float(predicted_distance) if distance <= 3*max(dt, .033) + .06 else float('inf'))
            costs.append(row)
        assigned = _assignment(costs, 1.0)
        used = set()
        seen_ids = set()
        for row, col in assigned:
            ident = track_ids[row]; track = self.tracks[ident]; i, j, position, _, pelvis = candidates[col]
            joints = self._fuse(track['joints_tracker'], views_a[i], views_b[j], t_ns)
            dt = max((t_ns - track['seen']) / 1e9, .001)
            if _joint_position(joints, 'pelvis') is None:
                pelvis = np.array([position[0], track['position3d'][1], position[1]])
            track['velocity'] = .5*track['velocity'] + .5*(pelvis-track['position3d'])/dt
            track['position'] = position; track['position3d'] = pelvis; track['seen'] = t_ns; track['joints'] = joints
            used.add(col); seen_ids.add(ident)
        for col, (i, j, position, joints, pelvis) in enumerate(candidates):
            if col in used or not self.area.contains(position): continue
            if self.next_id > 0xffffffff: raise ValueError('track id exceeds u32')
            if any(ident not in seen_ids and 0 <= t_ns-track['seen'] <= 500_000_000
                   and np.linalg.norm(pelvis-track['position3d']) < .75
                   for ident, track in self.tracks.items()):
                self.id_switches += 1
            tracker = JointTracker(self.Ka, self.a, self.b, self.Kb, self.joint_residual_px)
            joints = self._fuse(tracker, views_a[i], views_b[j], t_ns)
            if _joint_position(joints, 'pelvis') is None:
                pelvis = np.array([position[0], 1., position[1]])
            ident = self.next_id; self.next_id += 1
            self.tracks[ident] = dict(position=position, position3d=pelvis, velocity=np.zeros(3), seen=t_ns, joints=joints, joints_tracker=tracker, entered=t_ns)
            seen_ids.add(ident)
        # Unmatched detections can update only an existing track, using its own ray depth.
        for side, indices, views, K, pose in (('a', unmatched_a, views_a, self.Ka, self.a), ('b', unmatched_b, views_b, self.Kb, self.b)):
            options = []
            available = [ident for ident in self.tracks if ident not in seen_ids]
            for ident in available:
                track = self.tracks[ident]
                R, t = pose; camera_p = K @ (R @ track['position3d'] + t)
                expected = camera_p[:2] / camera_p[2]
                row = []
                for idx in indices:
                    landmark = views[idx].get('pelvis')
                    row.append(float(np.linalg.norm(landmark[0] - expected)) if landmark else float('inf'))
                options.append(row)
            for row, col in _assignment(options, 45.):
                ident = available[row]; track = self.tracks[ident]
                a = views[indices[col]] if side == 'a' else {}
                b = views[indices[col]] if side == 'b' else {}
                joints = self._fuse(track['joints_tracker'], a, b, t_ns)
                position = _floor_point(joints)
                pelvis = _body_position(joints)
                if position is None or pelvis is None or np.linalg.norm(pelvis-track['position3d']) > 3*max((t_ns-track['seen'])/1e9, .033)+.06: continue
                track['position'] = position; track['position3d'] = pelvis; track['seen'] = t_ns; track['joints'] = joints
                seen_ids.add(ident)
        outside = 0
        for ident in list(seen_ids):
            track = self.tracks[ident]
            if self.area.signed_distance(track['position']) < -.1:
                del self.tracks[ident]; seen_ids.remove(ident); outside += 1
        # A fresh single-view detection has no room-space floor point yet.
        outside += sum(not self.area.contains(item[2]) for col, item in enumerate(candidates) if col not in used)
        visible = [dict(id=ident, joints=self.tracks[ident]['joints']) for ident in sorted(seen_ids, key=lambda ident: (self.tracks[ident]['entered'], ident))]
        limit = 1 if self.mode == 'single' else self.max_people
        return dict(people=visible[:limit], detected=detected, outside=min(outside, detected), unmatched_a=len(unmatched_a), unmatched_b=len(unmatched_b), id_switches=self.id_switches,
                    accepted_errors_px=diagnostics['accepted_errors_px'], refused_pairs=diagnostics['refused_pairs'])


def validate_message(msg):
    if msg.get('v') not in (0, 1) or msg.get('space')!='room' or msg.get('source') not in ('mediapipe-stereo','mediapipe-mono'): raise ValueError('invalid pose stream header')
    if not isinstance(msg.get('frame'),int) or msg['frame']<0: raise ValueError('invalid frame counter')
    if not isinstance(msg.get('t_capture_ns'),int) or not isinstance(msg.get('t_send_ns'),int) or msg['t_send_ns']<msg['t_capture_ns']: raise ValueError('invalid timestamps')
    if msg['v'] == 1:
        if msg.get('mode') not in ('single', 'multi'): raise ValueError('invalid people mode')
        if any(not isinstance(msg.get(k), int) or msg[k] < 0 for k in ('detected', 'outside')) or msg['outside'] > msg['detected']:
            raise ValueError('invalid people counts')
        people = msg.get('people')
        if not isinstance(people, list) or len(people) > 4 or len(people) > msg['detected']:
            raise ValueError('invalid people list')
        ids = [person.get('id') for person in people]
        if any(type(ident) is not int or ident < 0 or ident > 0xffffffff for ident in ids) or len(set(ids)) != len(ids):
            raise ValueError('invalid person id')
        lists = [person.get('joints') for person in people]
    else:
        lists = [msg.get('joints')]
    if any(not isinstance(joints, list) for joints in lists): raise ValueError('invalid joints list')
    for j in (j for joints in lists for j in joints):
        if not isinstance(j, dict): raise ValueError('invalid joint')
        if j.get('name') not in JOINT_NAMES: raise ValueError('invalid joint name')
        if any(not isinstance(j.get(k),(float,int)) or not math.isfinite(j[k]) for k in ('x','y','z','conf')) or not 0<=j['conf']<=1: raise ValueError('invalid joint coordinates or confidence')
    return True


def udp_sender():
    """A UDP socket that can send datagrams up to 64 KB. macOS refuses datagrams larger than
    its send buffer (net.inet.udp.maxdgram, 9216 bytes by default) with "Message too long"."""
    sock=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,65536)
    return sock


class PoseSender:
    def __init__(self,target): self.target=target; self.socket=udp_sender(); self.frame=0
    def send(self,capture_ns,joints,*,mode='single',detected=0,outside=0,stream_version=0,source='mediapipe-stereo'):
        msg=dict(v=stream_version,source=source,frame=self.frame,t_capture_ns=int(capture_ns),t_send_ns=time.monotonic_ns(),space='room')
        if stream_version == 0: msg['joints'] = joints
        elif stream_version == 1: msg.update(mode=mode,detected=detected,outside=outside,people=joints)
        else: raise ValueError('stream version must be 0 or 1')
        validate_message(msg)
        self.socket.sendto(json.dumps(msg,separators=(',',':')).encode(),self.target)
        self.frame+=1
        return msg
    def close(self): self.socket.close()


PREVIEW_MAGIC=b'SBFP'
PREVIEW_HEADER=struct.Struct('<4sBBIHH')  # magic, version 1, side, frame, width, height; JPEG follows
PREVIEW_MAX_BYTES=60_000
BONES=[('left_shoulder','right_shoulder'),('left_hip','right_hip'),('left_shoulder','left_hip'),('right_shoulder','right_hip'),
       ('left_shoulder','left_elbow'),('left_elbow','left_wrist'),('right_shoulder','right_elbow'),('right_elbow','right_wrist'),
       ('left_hip','left_knee'),('left_knee','left_ankle'),('right_hip','right_knee'),('right_knee','right_ankle'),('nose','neck')]
PERSON_COLORS=[(60,230,90),(255,170,40),(80,170,255),(240,90,200)]


IGNORED_COLOR=(150,150,150)
AREA_COLOR=(255,220,0)
FOOT_INSIDE=(60,230,90)
FOOT_OUTSIDE=(255,60,60)


def _pixel(xy, scale, w0, h0):
    x,y=(float(v) for v in xy)
    if not (math.isfinite(x) and math.isfinite(y)) or not (-w0<=x<=2*w0 and -h0<=y<=2*h0): return None
    return (int(round(x*scale)),int(round(y*scale)))


def encode_preview(frame_rgb, poses_px, side, frame_no, width=480, styles=None, outline_px=None, feet=None):
    """A small JPEG of one camera frame with the detected skeletons, as one UDP datagram.

    `styles` gives each pose's tracker status: 'tracked' poses are drawn in colour, any other
    status (ignored, outside, unplaced) in grey. `outline_px` is the taped area as the
    calibration sees it; `feet` are ((x, y), inside) floor points, green inside, red outside."""
    if side not in (0,1): raise ValueError('preview side must be 0 or 1')
    if frame_rgb.ndim!=3 or frame_rgb.shape[2]!=3: raise ValueError('preview needs an RGB frame')
    h0,w0=frame_rgb.shape[:2]
    scale=width/w0; height=max(1,round(h0*scale))
    small=cv2.resize(frame_rgb,(width,height),interpolation=cv2.INTER_AREA)
    bgr=cv2.cvtColor(small,cv2.COLOR_RGB2BGR)
    if outline_px is not None:
        pts=[_pixel(xy,scale,w0,h0) for xy in np.asarray(outline_px,float).reshape(-1,2)]
        for a,b in zip(pts,pts[1:]):
            if a is not None and b is not None: cv2.line(bgr,a,b,AREA_COLOR[::-1],2,cv2.LINE_AA)
    coloured=0
    for n,pose in enumerate(poses_px):
        tracked=styles is None or (n<len(styles) and styles[n]=='tracked')
        if tracked: color=PERSON_COLORS[coloured%len(PERSON_COLORS)][::-1]; coloured+=1
        else: color=IGNORED_COLOR
        pts={}
        for name,(xy,conf) in pose.items():
            if conf<.3: continue
            p=_pixel(xy,scale,w0,h0)
            if p is not None: pts[name]=p
        for a,b in BONES:
            if a in pts and b in pts: cv2.line(bgr,pts[a],pts[b],color,2 if tracked else 1,cv2.LINE_AA)
        for p in pts.values(): cv2.circle(bgr,p,3 if tracked else 2,color,-1,cv2.LINE_AA)
    for xy,inside in feet or []:
        p=_pixel(xy,scale,w0,h0)
        if p is not None: cv2.circle(bgr,p,6,(FOOT_INSIDE if inside else FOOT_OUTSIDE)[::-1],-1,cv2.LINE_AA)
    for quality in (70,50,35,20):
        ok,jpeg=cv2.imencode('.jpg',bgr,[cv2.IMWRITE_JPEG_QUALITY,quality])
        if ok and PREVIEW_HEADER.size+len(jpeg)<=PREVIEW_MAX_BYTES:
            return PREVIEW_HEADER.pack(PREVIEW_MAGIC,1,side,frame_no&0xffffffff,width,height)+jpeg.tobytes()
    return None


class PreviewSender:
    """Sends at most one preview per camera every `interval_s`; never blocks tracking."""
    def __init__(self, target, interval_s=.1, clock=time.monotonic):
        self.target=target; self.interval_s=interval_s; self.clock=clock
        self.socket=udp_sender(); self.socket.setblocking(False)
        self.last=[None,None]; self.frames=[0,0]; self.errors=0
    def maybe_send(self, side, frame_rgb, poses_px, **overlay):
        now=self.clock()
        if self.last[side] is not None and now-self.last[side]<self.interval_s: return False
        self.last[side]=now; self.frames[side]+=1
        packet=encode_preview(frame_rgb,poses_px,side,self.frames[side],**overlay)
        if packet is None: return False
        try: self.socket.sendto(packet,self.target)
        except OSError as exc:
            self.errors+=1
            if self.errors==1: print(f'WARNING: camera preview send failed ({len(packet)} bytes): {exc}',file=sys.stderr,flush=True)
            return False
        return True
    def close(self): self.socket.close()


class ParentWatch:
    """Notices the app that started sensing going away. Sensing runs in its own process group,
    so a Cmd-Q, a closed Terminal or a crash of the app does not stop it; left running it would
    keep sending old previews and poses next to a new sensing process."""
    def __init__(self, getppid=None):
        self.getppid=getppid or (lambda: os.getppid())
        self.parent=self.getppid()
    def gone(self):
        return self.parent!=1 and self.getppid()!=self.parent


class StallWatch:
    """Camera stall detection that starts once the pose model has loaded.

    The first start on a new Mac imports MediaPipe (which builds matplotlib's font cache) and
    loads its libraries for the first time; that can take far longer than the `stall_s` a
    running camera may pause, so loading has its own limit, `startup_s`."""
    def __init__(self, stall_s=5., startup_s=180., clock=time.monotonic):
        self.stall_s=stall_s; self.startup_s=startup_s; self.clock=clock
        self.started=clock(); self.last=None
    def seen(self): self.last=self.clock()
    def check(self, ready):
        now=self.clock()
        if self.last is None:
            if not ready:
                if now-self.started>self.startup_s:
                    raise RuntimeError(f'pose model did not load within {self.startup_s:.0f} s')
                return
            self.last=now  # loaded: the stall clock starts now
        if now-self.last>self.stall_s:
            raise RuntimeError(f'camera stalled for {self.stall_s:g} s; run --list-cameras and check connection')


ANKLE_HEIGHT_M=.07


def project_floor(points_xz, K, R, t, dist=None, height=0.):
    """Room floor points (x, z) at `height` to camera pixels, through the lens model when given.
    Points behind or level with the camera come back NaN."""
    xz=np.asarray(points_xz,float).reshape(-1,2)
    P=np.column_stack([xz[:,0],np.full(len(xz),float(height)),xz[:,1]])
    R=np.asarray(R,float); t=np.asarray(t,float).ravel()
    out=np.full((len(xz),2),np.nan)
    front=(P@R.T+t)[:,2]>.05
    if front.any():
        rvec,_=cv2.Rodrigues(R)
        d=np.asarray(dist if dist is not None else np.zeros(5),float).ravel()
        px,_=cv2.projectPoints(P[front],rvec,t,np.asarray(K,float),d)
        out[front]=px.reshape(-1,2)
    return out


def area_outline(area, steps=16):
    """Closed polyline along the area's edge (x, z), densely sampled so lens curvature shows."""
    v=[np.asarray(p,float) for p in area.vertices]
    pts=[a+(b-a)*k/steps for a,b in zip(v,v[1:]+v[:1]) for k in range(steps)]
    return np.array(pts+[v[0]])


def lift_mono(view, world, K, R, t, prior_depth=None, ankle_height=ANKLE_HEIGHT_M):
    """One person's room joints from one calibrated camera.

    The ankle rays meet the plane at ankle height, which fixes their camera depth; every other
    joint sits on its own pixel ray at that depth plus its depth offset from MediaPipe's world
    landmarks (camera-aligned, metric). Without usable ankles, `prior_depth` (the person's last
    pelvis depth) anchors the pelvis instead. Returns None when nothing can be placed."""
    K=np.asarray(K,float); R=np.asarray(R,float); t=np.asarray(t,float).ravel()
    Kinv=np.linalg.inv(K); C=-R.T@t
    usable={n for n in view if n in world and view[n][1]>=.3 and world[n][1]>=.2}
    for n in usable:
        if not (np.isfinite(np.asarray(view[n][0],float)).all() and np.isfinite(np.asarray(world[n][0],float)).all()):
            return None
    if 'pelvis' not in usable: return None
    depths=[]; floor=[]; wz=[]
    for n in ('left_ankle','right_ankle'):
        if n not in usable: continue
        d=R.T@(Kinv@np.array([*view[n][0],1.]))
        if d[1]>=-1e-9: continue  # the ray does not go down to the floor
        s=(ankle_height-C[1])/d[1]
        if s<=0: continue
        P=C+s*d; z=(R@P+t)[2]
        if z<=.1: continue
        depths.append(z); floor.append(P[[0,2]]); wz.append(float(world[n][0][2]))
    if depths:
        anchor_depth=float(np.mean(depths)); anchor_wz=float(np.mean(wz))
    elif prior_depth is not None and math.isfinite(prior_depth) and prior_depth>.1:
        anchor_depth=float(prior_depth); anchor_wz=float(world['pelvis'][0][2])
    else:
        return None
    joints=[]; pelvis=None
    for n in sorted(usable):
        depth=anchor_depth+(float(world[n][0][2])-anchor_wz)
        if depth<=.1: continue
        X=R.T@(depth*(Kinv@np.array([*view[n][0],1.]))-t)
        joints.append(dict(name=n,x=float(X[0]),y=float(X[1]),z=float(X[2]),conf=float(np.clip(min(view[n][1],world[n][1]),0,1))))
        if n=='pelvis': pelvis=X; pelvis_depth=depth
    if pelvis is None: return None
    floor_xz=np.mean(floor,axis=0) if floor else pelvis[[0,2]]
    return dict(joints=joints,floor=np.asarray(floor_xz,float),pelvis=pelvis,depth=pelvis_depth)


class MonoTracker:
    """Persistent people from one camera: same area, entry-order and output rules as the
    two-camera tracker, with 3D from `lift_mono`."""
    def __init__(self, K, pose, area, mode='single', max_people=4, ankle_height=ANKLE_HEIGHT_M):
        if mode not in ('single','multi'): raise ValueError('people must be single or multi')
        if not isinstance(max_people,int) or not 1<=max_people<=4: raise ValueError('max people must be 1 to 4')
        self.K=np.asarray(K,float); self.R,self.t=(np.asarray(pose[0],float),np.asarray(pose[1],float).ravel())
        self.area=area; self.mode=mode; self.max_people=max_people; self.ankle_height=ankle_height
        self.tracks={}; self.next_id=0; self.id_switches=0

    def _prior(self, view):
        """Depth of the track whose pelvis projects nearest this detection's pelvis (80 px)."""
        if 'pelvis' not in view or not self.tracks: return None
        best=None
        for track in self.tracks.values():
            q=self.K@(self.R@track['pelvis']+self.t)
            if q[2]<=0: continue
            d=np.linalg.norm(q[:2]/q[2]-np.asarray(view['pelvis'][0],float))
            if d<80 and (best is None or d<best[0]): best=(d,track['depth'])
        return best[1] if best else None

    def process(self, views, worlds, t_ns):
        for ident,track in list(self.tracks.items()):
            if t_ns-track['seen']>1_000_000_000: del self.tracks[ident]
        candidates=[]
        status=[dict(status='unplaced',floor=None) for _ in views]
        for k,(view,world) in enumerate(zip(views,worlds)):
            person=lift_mono(view,world,self.K,self.R,self.t,None,self.ankle_height)
            if person is None:
                person=lift_mono(view,world,self.K,self.R,self.t,self._prior(view),self.ankle_height)
            if person is not None:
                person['view']=k; candidates.append(person)
                status[k]=dict(status='outside',floor=np.asarray(person['floor'],float))
        ids=list(self.tracks)
        costs=[]
        for ident in ids:
            track=self.tracks[ident]; dt=max(0,(t_ns-track['seen'])/1e9)
            costs.append([float(np.linalg.norm(c['floor']-track['floor'])) if np.linalg.norm(c['floor']-track['floor'])<=3*max(dt,.033)+.3 else float('inf') for c in candidates])
        used=set(); seen=set(); outside=0
        for row,col in _assignment(costs,1e9):
            track=self.tracks[ids[row]]; c=candidates[col]
            track.update(floor=c['floor'],pelvis=c['pelvis'],depth=c['depth'],joints=c['joints'],seen=t_ns,view=c['view'])
            used.add(col); seen.add(ids[row])
        for col,c in enumerate(candidates):
            if col in used: continue
            if not self.area.contains(c['floor']): outside+=1; continue
            if self.next_id>0xffffffff: raise ValueError('track id exceeds u32')
            ident=self.next_id; self.next_id+=1
            self.tracks[ident]=dict(floor=c['floor'],pelvis=c['pelvis'],depth=c['depth'],joints=c['joints'],seen=t_ns,entered=t_ns,view=c['view'])
            seen.add(ident)
        for ident in list(seen):
            if self.area.signed_distance(self.tracks[ident]['floor'])<-.1:
                del self.tracks[ident]; seen.remove(ident); outside+=1
        order=sorted(seen,key=lambda i:(self.tracks[i]['entered'],i))
        limit=1 if self.mode=='single' else self.max_people
        for n,i in enumerate(order): status[self.tracks[i]['view']]['status']='tracked' if n<limit else 'ignored'
        visible=[dict(id=i,joints=self.tracks[i]['joints']) for i in order]
        return dict(people=visible[:limit],detected=len(views),outside=outside,unmatched_a=0,unmatched_b=0,
                    id_switches=self.id_switches,accepted_errors_px=[],refused_pairs=0,views=status)
