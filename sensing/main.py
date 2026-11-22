"""Two-camera MediaPipe source. Arrival timestamps are taken after raw frame transfer."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import json
import logging
import os
from pathlib import Path
import queue
import select
import struct
import subprocess
import sys
import threading
import time

import cv2
import numpy as np

from core import NAMES, MonoTracker, ParentWatch, PreviewSender, StallWatch, TrackingArea, area_outline, project_floor, MultiPersonTracker, Pairer, PoseSender, calibrate, calibrate_lens, find_board, load_calibration, load_marks, select_camera, undistort_pixels

HERE=Path(__file__).resolve().parent
# A running camera may pause this long; loading the pose model may take up to STARTUP_S.
STALL_S=5.
STARTUP_S=180.


def matching_log_fields(errors_px, refused_pairs):
    median = f'{float(np.median(errors_px)):.1f}' if errors_px else 'n/a'
    return f'epipolar_median_px={median} refused_pairs={refused_pairs}'


def devices():
    p=subprocess.run([str(HERE/'camera-capture'),'--list'],capture_output=True,text=True,check=True)
    return json.loads(p.stdout)


def read_exact(fd,n,timeout=5):
    parts=[]; remaining=n; deadline=time.monotonic()+timeout
    while remaining:
        ready,_,_=select.select([fd],[],[],max(0,deadline-time.monotonic()))
        if not ready: raise RuntimeError('camera delivered no frame within 5 s; check Camera permission, then run --list-cameras')
        chunk=os.read(fd,remaining)
        if not chunk: raise RuntimeError('camera capture exited; check Camera permission and run --list-cameras')
        parts.append(chunk); remaining-=len(chunk)
    return b''.join(parts)


class Capture:
    def __init__(self,device):
        self.device=device
        self.proc=subprocess.Popen([str(HERE/'camera-capture'),'--id',device['id']],stdout=subprocess.PIPE,stderr=None,bufsize=0)
    def read(self):
        fd=self.proc.stdout.fileno()
        width,height,stride=struct.unpack('<III',read_exact(fd,12))
        if not (1<=width<=4096 and 1<=height<=4096 and width*4<=stride<=width*8):
            raise RuntimeError('camera returned an invalid frame size')
        raw=read_exact(fd,stride*height)
        arrival=time.monotonic_ns()
        bgra=np.ndarray((height,width,4),dtype=np.uint8,buffer=raw,strides=(stride,4,1))
        return arrival,cv2.cvtColor(bgra,cv2.COLOR_BGRA2RGB)
    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try: self.proc.wait(timeout=2)
            except subprocess.TimeoutExpired: self.proc.kill(); self.proc.wait(timeout=2)
        self.proc.stdout.close()


def click_marks(capture,marks):
    label=f"Click {len(marks)} marks: {capture.device['name']} | Enter accept, r reset, Esc cancel"
    points=[]; cv2.namedWindow(label,cv2.WINDOW_NORMAL)
    def callback(event,x,y,flags,param):
        if event==cv2.EVENT_LBUTTONDOWN and len(points)<len(marks): points.append((x,y))
    cv2.setMouseCallback(label,callback)
    try:
        while True:
            _,frame=capture.read()
            shown=cv2.cvtColor(frame,cv2.COLOR_RGB2BGR)
            for i,(x,y) in enumerate(points):
                cv2.circle(shown,(x,y),6,(0,255,0),-1)
                cv2.putText(shown,str(i),(x+8,y),cv2.FONT_HERSHEY_SIMPLEX,.8,(0,255,0),2)
            cv2.imshow(label,shown)
            key=cv2.waitKey(1)&255
            if key==27: raise RuntimeError('calibration cancelled')
            if key in (ord('r'),ord('R')): points.clear()
            if key in (10,13) and len(points)==len(marks):
                return points,(frame.shape[1],frame.shape[0])
    finally: cv2.destroyWindow(label)


def calibration_path(device, root=HERE):
    digest=hashlib.sha256(device['id'].encode()).hexdigest()[:16]
    return root/'runs'/'calibration'/f'{digest}.json'


def write_calibration(device, result, root=HERE):
    result['camera_name']=device['name']; result['camera_id']=device['id']
    path=calibration_path(device, root); path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    return result


def lens_path(camera_id, root=HERE):
    """Per-camera lens file. The name is the hex of the uniqueID, so the app can find it too."""
    return Path(root)/'runs'/'lens'/f"{str(camera_id).encode('utf-8').hex()[:200]}.json"


def load_lens(camera_id, image_size, root=HERE):
    """(K, distortion) measured for this camera, None when there is no lens file."""
    path=lens_path(camera_id,root)
    if not path.exists(): return None
    try:
        d=json.loads(path.read_text(encoding='utf-8'))
        K=np.asarray(d['intrinsics'],float); dist=np.asarray(d['distortion'],float).ravel()
        assert d.get('v')==1 and d['camera_id']==camera_id
        assert K.shape==(3,3) and np.isfinite(K).all() and K[0,0]>0 and K[1,1]>0
        assert dist.size in (4,5,8,12,14) and np.isfinite(dist).all()
    except (OSError,json.JSONDecodeError,KeyError,TypeError,ValueError,AssertionError) as exc:
        raise ValueError(f'malformed lens file {path}; redo the lens step') from exc
    if list(d.get('image_size',[]))!=list(image_size):
        raise ValueError(f"lens was measured at image size {d.get('image_size')} but the camera gives {list(image_size)}; redo the lens step")
    return K,dist


FRAME_SUFFIXES={'.png','.jpg','.jpeg'}


def lens_from_frames(frames_dir, camera_id, camera_name, pattern=(9,6), root=HERE, max_frames=200):
    """Find the checkerboard in saved frames of one camera, solve its lens, write the lens file."""
    files=sorted(p for p in Path(frames_dir).iterdir() if p.suffix.lower() in FRAME_SUFFIXES)[:max_frames]
    if not files: raise ValueError(f'no frames in {frames_dir}')
    views=[]; size=None
    for f in files:
        image=cv2.imread(str(f),cv2.IMREAD_GRAYSCALE)
        if image is None: continue
        here=(image.shape[1],image.shape[0])
        if size is None: size=here
        if here!=size: raise ValueError(f'frames have different sizes ({size} and {here})')
        corners=find_board(image,pattern)
        if corners is not None: views.append(corners)
    try:
        result=calibrate_lens(views,pattern,size)
    except ValueError as exc:
        raise ValueError(f'Lens for {camera_name}: board found in {len(views)} of {len(files)} frames; need at least 10. Move the board slowly, in good light, over the whole image. ({exc})') from exc
    if result['rms_px']>2:
        raise ValueError(f"Lens for {camera_name}: RMS {result['rms_px']:.2f} px is too high; capture again with a flat board and slower moves")
    result.update(camera_id=camera_id,camera_name=camera_name,frames=len(files),pattern=list(pattern))
    path=lens_path(camera_id,root); path.parent.mkdir(parents=True,exist_ok=True)
    tmp=path.with_suffix('.tmp'); tmp.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8'); tmp.replace(path)
    print(json.dumps({k:result[k] for k in ('camera_id','camera_name','rms_px','views','frames','coverage_pct','intrinsics')},allow_nan=False),flush=True)
    return result


def undistorter(K, dist):
    """A function mapping camera pixels to ideal pinhole pixels, or None without a lens model."""
    d=np.asarray(dist if dist is not None else [],float).ravel()
    if d.size==0 or not d.any(): return None
    K=np.asarray(K,float)
    return lambda pts: undistort_pixels(pts,K,d)


def calibrate_from_clicks(path, marks_path, cam_a, cam_b, fov, root=HERE):
    selected_ids=[cam_a]+([cam_b] if cam_b else [])
    if not cam_a or cam_a==cam_b:
        raise ValueError('one camera, or two distinct cameras, are required')
    try:
        payload=json.loads(Path(path).read_text(encoding='utf-8'))
        cameras=payload['cameras']
        if not isinstance(cameras,list) or len(cameras)!=len(selected_ids):
            raise ValueError(('two cameras are' if len(selected_ids)==2 else 'one camera is')+' required in clicks file')
    except (OSError, json.JSONDecodeError, KeyError, TypeError) as exc:
        raise ValueError(f'malformed clicks file {path}: {exc}') from exc
    marks=load_marks(marks_path)
    if {c.get('uniqueID') for c in cameras if isinstance(c,dict)} != set(selected_ids):
        raise ValueError('clicks file camera IDs must match selected cameras')
    results=[]
    for camera in cameras:
        try:
            device={'id':camera['uniqueID'],'name':camera['name']}
            size=camera['image_size']; clicks=camera['clicks']
            if not isinstance(device['name'],str) or not device['name']:
                raise ValueError('camera name is empty')
            if not isinstance(size,list) or len(size)!=2 or not all(isinstance(v,int) and 0<v<=8192 for v in size):
                raise ValueError('invalid image size')
            if not isinstance(clicks,list) or len(clicks)!=len(marks):
                raise ValueError('click count does not match marks file')
            indices=[i for i,p in enumerate(clicks) if p is not None]
            if 0 not in indices or len(indices)<4:
                raise ValueError('at least 4 visible marks including mark 0 are required')
            selected=marks[indices]
            points=[clicks[i] for i in indices]
            lens=load_lens(device['id'],size,root)
            result=calibrate(selected,points,size,fov,K=lens[0] if lens else None,dist=lens[1] if lens else None)
            result['mark_indices']=indices
            result['worst_mark']=indices[result['worst_mark']]
            results.append((device,result))
        except (KeyError,TypeError,IndexError,ValueError) as exc:
            raise ValueError(f'malformed clicks for camera {camera.get("uniqueID", "?")}: {exc}') from exc
    for device,result in results:
        print(json.dumps(write_calibration(device,result,root),allow_nan=False),flush=True)


def calibrate_camera(capture,marks,fov):
    clicks,size=click_marks(capture,marks)
    result=calibrate(marks,clicks,size,fov)
    write_calibration(capture.device,result)
    print(f"{capture.device['name']} ({capture.device['id']}): RMS {result['rms_px']:.2f} px; largest error mark {result['worst_mark']} = {result['reprojection_errors_px'][result['worst_mark']]:.2f} px; FOV {result['fov_used_degrees']:.1f} degrees")
    if result['rms_px']>5: print('WARNING: RMS exceeds 5 px; recheck mark order, clicks, camera movement, and zoom before measuring.',file=sys.stderr)
    return result


def landmarks(result,size,undistort=None):
    w,h=size
    poses=[]
    for pts in result.pose_landmarks or []:
        values={name:((float(pts[i].x*w),float(pts[i].y*h)),float(np.clip(pts[i].visibility,0,1))) for i,name in NAMES.items() if np.isfinite((pts[i].x,pts[i].y,pts[i].visibility)).all() and pts[i].visibility>=.2}
        if undistort is not None and values:
            names=list(values); fixed=undistort([values[n][0] for n in names])
            values={n:((float(fixed[k][0]),float(fixed[k][1])),values[n][1]) for k,n in enumerate(names) if np.isfinite(fixed[k]).all()}
        for derived,left,right in [('pelvis','left_hip','right_hip'),('neck','left_shoulder','right_shoulder')]:
            if left in values and right in values:
                a,ca=values[left]; b,cb=values[right]
                values[derived]=(((a[0]+b[0])/2,(a[1]+b[1])/2),min(ca,cb))
        if 'nose' in values: values['head']=values['nose']
        poses.append(values)
    return poses


def world_landmarks(result):
    """MediaPipe world landmarks per person: metres, camera-aligned axes, origin between the hips."""
    people=[]
    for pts in getattr(result,'pose_world_landmarks',None) or []:
        values={name:(np.array([float(pts[i].x),float(pts[i].y),float(pts[i].z)]),float(np.clip(pts[i].visibility,0,1)))
                for i,name in NAMES.items() if np.isfinite((pts[i].x,pts[i].y,pts[i].z,pts[i].visibility)).all() and pts[i].visibility>=.2}
        for derived,left,right in [('pelvis','left_hip','right_hip'),('neck','left_shoulder','right_shoulder')]:
            if left in values and right in values:
                values[derived]=((values[left][0]+values[right][0])/2,min(values[left][1],values[right][1]))
        if 'nose' in values: values['head']=values['nose']
        people.append(values)
    return people


def worker(side,capture,first_frame,size,output,errors,stop,model,num_poses,undistort=None,preview=None,with_world=False,with_frame=False,ready=None):
    """`with_frame` also hands the frame and its raw (lens-distorted) landmarks to the caller,
    which then draws the preview itself after tracking."""
    try:
        import mediapipe as mp
        from mediapipe.tasks import python
        from mediapipe.tasks.python import vision
        options=vision.PoseLandmarkerOptions(base_options=python.BaseOptions(model_asset_path=str(model)),running_mode=vision.RunningMode.VIDEO,num_poses=num_poses)
        with vision.PoseLandmarker.create_from_options(options) as detector:
            if ready is not None: ready.set()
            last_ms=-1; pending=first_frame
            while not stop.is_set():
                arrival,frame=pending if pending is not None else capture.read()
                pending=None
                image=mp.Image(image_format=mp.ImageFormat.SRGB,data=frame)
                stamp=max(last_ms+1,arrival//1_000_000); last_ms=stamp
                found=detector.detect_for_video(image,stamp)
                views=landmarks(found,size,undistort)
                if with_frame: output.put((side,(arrival,(views,world_landmarks(found),frame,landmarks(found,size)))))
                else: output.put((side,(arrival,(views,world_landmarks(found)) if with_world else views)))
                if preview is not None: preview.maybe_send(0 if side=='a' else 1,frame,landmarks(found,size))
    except Exception as exc:
        errors.put((side,str(exc))); stop.set()


def run_mono(args, all_devices):
    """One camera: depth from the floor (lift_mono), same output and log fields as two cameras."""
    device=select_camera(all_devices,args.cam_a)
    marks=load_marks(args.marks)
    cap=Capture(device)
    try:
        first=cap.read(); cap.first=first
        size=(first[1].shape[1],first[1].shape[0])
        print(f"Opened: {device['name']} ({device['id']}); {size[0]}x{size[1]}",flush=True)
        if args.calibrate:
            calibrate_camera(cap,marks,args.fov); return
        path=calibration_path(device,HERE)
        if not path.exists(): raise ValueError(f'no calibration for {device["name"]}; run with --calibrate first')
        cal=load_calibration(path,device,size)
        print(f"Calibration: {device['name']} RMS {cal['rms_px']:.2f} px; lens {'corrected' if cal['distortion'] else 'not corrected'}")
        if cal['rms_px']>5: print('WARNING: calibration RMS above 5 px; consider recalibration.',file=sys.stderr)
        print('Mode: one camera; position from the feet on the floor, so jumps read as moving away from the camera',flush=True)
        host,port=args.target.rsplit(':',1)
        sender=PoseSender((host,int(port)))
        run_dir=HERE/'runs'/datetime.now(timezone.utc).strftime('mono-%Y%m%dT%H%M%S%fZ')
        run_dir.mkdir(parents=True)
        logging.basicConfig(level=logging.INFO,format='%(asctime)s %(levelname)s %(message)s',handlers=[logging.StreamHandler(),logging.FileHandler(run_dir/'run.log')])
        print(f'Run log: {run_dir / "run.log"}')
        stream=open(run_dir/'joints.csv','w',newline='',encoding='utf-8')
        writer=csv.writer(stream); writer.writerow(['frame','t_capture_ns','id','name','x','y','z','conf'])
        q=queue.Queue(maxsize=8); errors=queue.Queue(); stop=threading.Event()
        preview=None
        if not args.no_preview:
            phost,pport=args.preview_target.rsplit(':',1)
            preview=PreviewSender((phost,int(pport)))
        num_poses=3 if args.people=='single' else args.max_people+2
        loaded=threading.Event()
        print('Loading the pose model (the first start on a Mac can take a minute)',flush=True)
        thread=threading.Thread(target=worker,args=('a',cap,cap.first,size,q,errors,stop,HERE/'pose_landmarker_full.task',num_poses,undistorter(cal['intrinsics'],cal['distortion']),None,True),
                                kwargs=dict(with_frame=preview is not None,ready=loaded),daemon=True)
        thread.start()
        area=TrackingArea.from_marks(marks,args.area_margin)
        tracker=MonoTracker(np.asarray(cal['intrinsics']),(np.asarray(cal['rotation']),np.asarray(cal['translation'])),
                            area,args.people,args.max_people)
        lens=(cal['intrinsics'],cal['rotation'],cal['translation'],cal['distortion'] or None)
        # The taped area as this calibration sees it, drawn on the raw camera frame.
        outline=project_floor(area_outline(TrackingArea.from_marks(marks)),*lens)
        count=0; frames=0; misses=0; latencies=[]; people=0; outside=0
        last_report=time.monotonic(); watch=StallWatch(STALL_S,STARTUP_S); parent=ParentWatch()
        try:
            while True:
                if not errors.empty(): raise RuntimeError(f'camera worker failed: {errors.get()}')
                if stop.is_set(): break
                if parent.gone():
                    logging.warning('The app that started sensing has exited; stopping'); break
                try: _,(arrival,payload_in)=q.get(timeout=.1)
                except queue.Empty:
                    watch.check(loaded.is_set())
                    continue
                watch.seen(); count+=1
                views,worlds=payload_in[:2]
                result=tracker.process(views,worlds,arrival)
                if preview is not None and len(payload_in)==4:
                    status=result['views']
                    feet=[(project_floor(v['floor'],*lens)[0],v['status'] in ('tracked','ignored')) for v in status if v['floor'] is not None]
                    preview.maybe_send(0,payload_in[2],payload_in[3],styles=[v['status'] for v in status],outline_px=outline,feet=feet)
                selected=result['people']
                payload=selected[0]['joints'] if selected and args.stream_version==0 else ([] if args.stream_version==0 else selected)
                msg=sender.send(arrival,payload,mode=args.people,detected=result['detected'],outside=result['outside'],stream_version=args.stream_version,source='mediapipe-mono')
                frames+=1; misses+=not bool(selected); latencies.append((msg['t_send_ns']-arrival)/1e6)
                people+=len(selected); outside+=result['outside']
                for person in selected:
                    for j in person['joints']: writer.writerow([msg['frame'],arrival,person['id'],j['name'],j['x'],j['y'],j['z'],j['conf']])
                now=time.monotonic()
                if now-last_report>=1:
                    d=now-last_report
                    logging.info('fps_a=%.1f fps_b=0.0 pair_rate=%.1f skew_ms_p95=0.0 latency_ms_p95=%.1f tracking_loss_pct=%.1f dropped_a=0 dropped_b=0 people=%.1f outside=%d id_switches=%d unmatched_a=0 unmatched_b=0 epipolar_median_px=n/a refused_pairs=0 cameras=1',
                                 count/d,frames/d,float(np.percentile(latencies,95)) if latencies else 0,100*misses/max(1,frames),people/max(1,frames),outside,tracker.id_switches)
                    stream.flush(); count=0; frames=0; misses=0; latencies=[]; people=0; outside=0; last_report=now
        except KeyboardInterrupt: pass
        finally:
            stop.set(); sender.close(); stream.close()
            if preview is not None: preview.close()
            thread.join(timeout=2)
    finally:
        if cap.proc.poll() is None: cap.close()


def run(args):
    if args.lens_from_frames:
        if not args.cam_id: raise ValueError('--cam-id is required with --lens-from-frames')
        lens_from_frames(args.lens_from_frames,args.cam_id,args.cam_name,args.pattern)
        return
    if args.calibrate_from_clicks:
        calibrate_from_clicks(args.calibrate_from_clicks,args.marks,args.cam_a,args.cam_b,args.fov)
        return
    all_devices=devices()
    if args.list_cameras:
        for d in all_devices: print(f"{d['name']}\t{d['id']}")
        return
    if not args.cam_a: raise ValueError('--cam-a is required (and --cam-b for two cameras); run --list-cameras')
    if not args.cam_b: return run_mono(args,all_devices)
    da=select_camera(all_devices,args.cam_a); db=select_camera(all_devices,args.cam_b)
    if da['id']==db['id']: raise ValueError('two distinct cameras are required')
    marks=load_marks(args.marks)
    captures=[]
    try:
        for d in (da,db):
            cap=Capture(d); captures.append(cap)
            first=cap.read()
            print(f"Opened: {d['name']} ({d['id']}); {first[1].shape[1]}x{first[1].shape[0]}",flush=True)
            cap.first=first
        if args.calibrate:
            for cap in captures: calibrate_camera(cap,marks,args.fov)
            return
        cals=[]
        for cap in captures:
            size=(cap.first[1].shape[1],cap.first[1].shape[0])
            path=calibration_path(cap.device)
            if not path.exists(): raise ValueError(f'no calibration for {cap.device["name"]}; run with --calibrate first')
            cal=load_calibration(path,cap.device,size)
            print(f"Calibration: {cap.device['name']} RMS {cal['rms_px']:.2f} px; lens {'corrected' if cal['distortion'] else 'not corrected'}")
            if cal['rms_px']>5: print('WARNING: calibration RMS above 5 px; consider recalibration.',file=sys.stderr)
            cals.append(cal)
        host,port=args.target.rsplit(':',1)
        sender=PoseSender((host,int(port)))
        run_dir=HERE/'runs'/datetime.now(timezone.utc).strftime('stereo-%Y%m%dT%H%M%S%fZ')
        run_dir.mkdir(parents=True)
        logging.basicConfig(level=logging.INFO,format='%(asctime)s %(levelname)s %(message)s',handlers=[logging.StreamHandler(),logging.FileHandler(run_dir/'run.log')])
        print(f'Run log: {run_dir / "run.log"}')
        stream=open(run_dir/'joints.csv','w',newline='',encoding='utf-8')
        writer=csv.writer(stream); writer.writerow(['frame','t_capture_ns','id','name','x','y','z','conf'])
        q=queue.Queue(maxsize=8); errors=queue.Queue(); stop=threading.Event()
        preview=None
        if not args.no_preview:
            phost,pport=args.preview_target.rsplit(':',1)
            preview=PreviewSender((phost,int(pport)))
        threads=[]; loaded=[]
        num_poses=3 if args.people=='single' else args.max_people+2
        print('Loading the pose model (the first start on a Mac can take a minute)',flush=True)
        for side,cap in zip('ab',captures):
            event=threading.Event(); loaded.append(event)
            size=(cap.first[1].shape[1],cap.first[1].shape[0])
            cal=cals[0 if side=='a' else 1]
            thread=threading.Thread(target=worker,args=(side,cap,cap.first,size,q,errors,stop,HERE/'pose_landmarker_full.task',num_poses,undistorter(cal['intrinsics'],cal['distortion']),preview),
                                  kwargs=dict(ready=event),daemon=True)
            thread.start(); threads.append(thread)
        tracker=MultiPersonTracker(np.asarray(cals[0]['intrinsics']),
                                  (np.asarray(cals[0]['rotation']),np.asarray(cals[0]['translation'])),
                                  np.asarray(cals[1]['intrinsics']),
                                  (np.asarray(cals[1]['rotation']),np.asarray(cals[1]['translation'])),
                                  TrackingArea.from_marks(marks,args.area_margin),args.people,args.max_people,
                                  calibration_rms_px=(cals[0]['rms_px'],cals[1]['rms_px']),
                                  match_threshold_px=args.match_threshold_px,
                                  tolerance_px=args.tolerance_px)
        print(f'Matching threshold: {tracker.match_threshold_px:.1f} px',flush=True)
        if args.tolerance_px is not None:
            print(f'Calibration tolerance: {args.tolerance_px:g} px (quick test; accuracy reduced above 5 px)',flush=True)
        pairer=Pairer(int(args.pair_ms*1e6)); counts={'a':0,'b':0}; pairs=0; misses=0; skews=[]; latencies=[]; people=0; outside=0; unmatched_a=0; unmatched_b=0; epipolar_errors=[]; refused_pairs=0
        last_report=time.monotonic(); watch=StallWatch(STALL_S,STARTUP_S); parent=ParentWatch()
        try:
            while True:
                if not errors.empty(): raise RuntimeError(f'camera worker failed: {errors.get()}')
                if stop.is_set(): break
                if parent.gone():
                    logging.warning('The app that started sensing has exited; stopping'); break
                try: side,item=q.get(timeout=.1)
                except queue.Empty:
                    watch.check(all(e.is_set() for e in loaded))
                    continue
                watch.seen(); counts[side]+=1
                for a,b,skew in pairer.push(side,item):
                    t_capture=min(a[0],b[0]); result=tracker.process(a[1],b[1],t_capture)
                    selected=result['people']
                    payload=selected[0]['joints'] if selected and args.stream_version==0 else ([] if args.stream_version==0 else selected)
                    msg=sender.send(t_capture,payload,mode=args.people,detected=result['detected'],outside=result['outside'],stream_version=args.stream_version)
                    pairs+=1; misses+=not bool(selected); skews.append(skew/1e6); latencies.append((msg['t_send_ns']-t_capture)/1e6)
                    people+=len(selected); outside+=result['outside']; unmatched_a+=result['unmatched_a']; unmatched_b+=result['unmatched_b']
                    epipolar_errors.extend(result['accepted_errors_px']); refused_pairs+=result['refused_pairs']
                    for person in selected:
                        for j in person['joints']: writer.writerow([msg['frame'],t_capture,person['id'],j['name'],j['x'],j['y'],j['z'],j['conf']])
                now=time.monotonic()
                if now-last_report>=1:
                    duration=now-last_report
                    logging.info('fps_a=%.1f fps_b=%.1f pair_rate=%.1f skew_ms_p95=%.1f latency_ms_p95=%.1f tracking_loss_pct=%.1f dropped_a=%d dropped_b=%d people=%.1f outside=%d id_switches=%d unmatched_a=%d unmatched_b=%d %s',counts['a']/duration,counts['b']/duration,pairs/duration,float(np.percentile(skews,95)) if skews else 0,float(np.percentile(latencies,95)) if latencies else 0,100*misses/max(1,pairs),pairer.dropped_a,pairer.dropped_b,people/max(1,pairs),outside,tracker.id_switches,unmatched_a,unmatched_b,matching_log_fields(epipolar_errors,refused_pairs))
                    stream.flush(); counts={'a':0,'b':0}; pairs=0; misses=0; skews=[]; latencies=[]; people=0; outside=0; unmatched_a=0; unmatched_b=0; epipolar_errors=[]; refused_pairs=0; last_report=now
        except KeyboardInterrupt: pass
        finally:
            stop.set(); sender.close(); stream.close()
            if preview is not None: preview.close()
            for cap in captures: cap.close()
            for thread in threads: thread.join(timeout=2)
    finally:
        for cap in captures:
            if cap.proc.poll() is None: cap.close()


def main():
    parser=argparse.ArgumentParser()
    def max_people(value):
        try: count=int(value)
        except ValueError as exc: raise argparse.ArgumentTypeError('max people must be 1 to 4') from exc
        if not 1<=count<=4: raise argparse.ArgumentTypeError('max people must be 1 to 4')
        return count
    def area_margin(value):
        try: margin=float(value)
        except ValueError as exc: raise argparse.ArgumentTypeError('area margin must be finite and nonnegative') from exc
        if not np.isfinite(margin) or margin<0: raise argparse.ArgumentTypeError('area margin must be finite and nonnegative')
        return margin
    def match_threshold(value):
        try: threshold=float(value)
        except ValueError as exc: raise argparse.ArgumentTypeError('match threshold must be from 1 to 20 px') from exc
        if not np.isfinite(threshold) or not 1<=threshold<=20: raise argparse.ArgumentTypeError('match threshold must be from 1 to 20 px')
        return threshold
    parser.add_argument('--list-cameras',action='store_true')
    parser.add_argument('--calibrate',action='store_true')
    parser.add_argument('--calibrate-from-clicks',type=Path)
    parser.add_argument('--cam-a'); parser.add_argument('--cam-b')
    parser.add_argument('--marks',type=Path,default=HERE/'marks-example.json')
    parser.add_argument('--fov',type=float,default=60.)
    parser.add_argument('--pair-ms',type=float,default=17.,help='maximum arrival-time difference, half of a 30 fps frame period')
    parser.add_argument('--target',default='127.0.0.1:9600')
    parser.add_argument('--preview-target',default='127.0.0.1:9610',help='UDP target for small camera previews with the skeleton')
    parser.add_argument('--no-preview',action='store_true')
    parser.add_argument('--people',choices=('single','multi'),default='single')
    parser.add_argument('--max-people',type=max_people,default=4)
    parser.add_argument('--area-margin',type=area_margin,default=0.)
    parser.add_argument('--stream-version',type=int,choices=(0,1),default=1)
    parser.add_argument('--match-threshold-px',type=match_threshold)
    def tolerance(value):
        try: t=float(value)
        except ValueError as exc: raise argparse.ArgumentTypeError('calibration tolerance must be from 1 to 100 px') from exc
        if not np.isfinite(t) or not 1<=t<=100: raise argparse.ArgumentTypeError('calibration tolerance must be from 1 to 100 px')
        return t
    parser.add_argument('--tolerance-px',type=tolerance,help='accept calibration error up to this many px for quick tests (default 5)')
    def pattern(value):
        try: cols,rows=(int(v) for v in value.lower().split('x'))
        except ValueError as exc: raise argparse.ArgumentTypeError('pattern is inner corners like 9x6') from exc
        if not (3<=cols<=30 and 3<=rows<=30): raise argparse.ArgumentTypeError('pattern is inner corners like 9x6')
        return cols,rows
    parser.add_argument('--lens-from-frames',type=Path,help='folder of saved frames of one camera showing the checkerboard')
    parser.add_argument('--cam-id'); parser.add_argument('--cam-name',default='camera')
    parser.add_argument('--pattern',type=pattern,default=(9,6))
    args=parser.parse_args()
    try: run(args)
    except (ValueError,RuntimeError,subprocess.CalledProcessError) as exc:
        parser.exit(2,f'Error: {exc}\n')

if __name__=='__main__': main()
