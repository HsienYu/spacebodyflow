import json
import socket
import sys
from pathlib import Path

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import (calibrate, load_calibration, select_camera, Pairer, triangulate,
                  JointTracker, PoseSender, validate_message, load_marks)

K = np.array([[900., 0, 640.], [0, 900., 360.], [0, 0, 1.]])
SIZE = (1280, 720)

def camera(center):
    center = np.array(center, float)
    target = np.array([1., .7, 1.])
    forward = (target-center); forward /= np.linalg.norm(forward)
    right = np.cross([0, 1, 0], forward); right /= np.linalg.norm(right)
    down = np.cross(forward, right)
    R = np.stack((right, down, forward))
    return R, -R @ center

def project(points, R, t):
    points = np.asarray(points, float)
    p = (R @ points.T).T + t
    return (K[:2, :2] @ (p[:, :2] / p[:, 2, None]).T).T + K[:2, 2]

FLOOR = np.array([[0,0,0],[2,0,0],[2,0,2],[0,0,2],[1,0,0],[2,0,1],[1,0,2],[0,0,1]], float)

@pytest.mark.parametrize('count', [4, 6, 8])
def test_calibration_recovers_floor_pose(count):
    R,t = camera((1,2.2,-3))
    marks = FLOOR[:count]
    result = calibrate(marks, project(marks,R,t), SIZE, fov_degrees=71.075)
    assert np.linalg.norm(result['rotation']-R) < .02
    assert np.linalg.norm(result['translation']-t) < .05
    assert result['rms_px'] < .1

def test_calibration_with_height_and_noise():
    R,t = camera((1,2.2,-3))
    marks = np.vstack((FLOOR, [1,1.5,1]))
    pixels = project(marks,R,t) + np.random.default_rng(4).normal(0,.2,(9,2))
    result = calibrate(marks,pixels,SIZE,fov_degrees=71.075)
    assert np.linalg.norm(result['translation']-t) < .1
    assert result['rms_px'] < 1

@pytest.mark.parametrize('marks,match', [ (FLOOR[:3],'at least 4'), (np.array([[0,0,0],[1,0,0],[2,0,0],[3,0,0]]),'collinear'), (np.array([[0,0,0],[1,0,0],[1,0,0],[0,0,1]]),'duplicate') ])
def test_bad_marks(marks, match):
    with pytest.raises(ValueError, match=match): calibrate(marks,np.zeros((len(marks),2)),SIZE)

def test_click_count_and_swapped_marks():
    R,t=camera((1,2.2,-3)); pixels=project(FLOOR,R,t)
    with pytest.raises(ValueError,match='click count'): calibrate(FLOOR,pixels[:-1],SIZE)
    pixels[[1,3]]=pixels[[3,1]]
    result=calibrate(FLOOR,pixels,SIZE,fov_degrees=71.075)
    assert result['rms_px'] > 5
    assert result['worst_mark'] == int(np.argmax(result['reprojection_errors_px']))

def test_triangulation_exact_noise_and_behind():
    a=camera((-.5,2,-3)); b=camera((3,2,-1)); p=np.array([1.,1.,1.])
    u=project([p],*a)[0]; v=project([p],*b)[0]
    got=triangulate(u,v,K,*a,*b)
    assert np.linalg.norm(got-p)<1e-6
    noisy=triangulate(u+[.5,-.3],v+[-.4,.2],K,*a,*b)
    assert np.linalg.norm(noisy-p)<.03
    assert triangulate(project([[1,1,-8]],*a)[0],v,K,*a,*b,max_residual_px=1) is None

def test_small_baseline_flagged():
    a=camera((0,2,-3)); b=camera((.001,2,-3))
    p=[1,1,1]
    with pytest.raises(ValueError,match='baseline'):
        triangulate(project([p],*a)[0],project([p],*b)[0],K,*a,*b)

def test_single_camera_fallback_age_and_confidence():
    a=camera((-.5,2,-3)); b=camera((3,2,-1)); p=np.array([1.,1.,1.]); u=project([p],*a)[0]
    tracker=JointTracker(K,a,b)
    tracker.update('left_wrist',u,.8,project([p],*b)[0],.9,1_000_000_000)
    got=tracker.update('left_wrist',u,.8,None,0,1_400_000_000)
    assert got['conf']==pytest.approx(.4)
    assert np.linalg.norm(np.array([got[k] for k in ('x','y','z')])-p)<1e-5
    assert tracker.update('left_wrist',u,.8,None,0,1_600_000_001) is None

def test_pairing_nearest_skew_stall():
    pairer=Pairer(17_000_000)
    assert pairer.push('a',(100_000_000,'a0'))==[]
    assert pairer.push('a',(130_000_000,'a1'))==[]
    pairs=pairer.push('b',(128_000_000,'b0'))
    assert len(pairs)==1 and pairs[0][0][1]=='a1' and pairs[0][2]==2_000_000
    assert pairer.dropped_a==1
    assert pairer.push('b',(200_000_000,'b1'))==[]
    assert pairer.push('a',(230_000_000,'a2'))==[]
    assert pairer.dropped_b==1

def test_camera_selection():
    devices=[{'name':'Webcam','id':'id-1'},{'name':'Webcam','id':'id-2'},{'name':'iPhone','id':'id-3'}]
    assert select_camera(devices,'id-2')['id']=='id-2'
    assert select_camera(devices,'iPhone')['id']=='id-3'
    with pytest.raises(ValueError,match='ambiguous.*id-1.*id-2'): select_camera(devices,'Webcam')
    with pytest.raises(ValueError,match='not found'): select_camera(devices,'bad')

def test_marks_and_calibration_version(tmp_path):
    path=tmp_path/'marks.json'; path.write_text(json.dumps({'marks':[{'x':0,'y':0,'z':0}]*3}))
    with pytest.raises(ValueError,match='duplicate|at least 4'): load_marks(path)
    path.write_text('{broken')
    with pytest.raises(ValueError,match='malformed'): load_calibration(path)
    path.write_text('{"v":99}')
    with pytest.raises(ValueError,match='version'): load_calibration(path)
    path.write_text('[]')
    with pytest.raises(ValueError,match='malformed'): load_calibration(path)

def test_stream_contract_and_udp():
    listener=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); listener.bind(('127.0.0.1',0)); listener.settimeout(1)
    sender=PoseSender(('127.0.0.1',listener.getsockname()[1]))
    msg=sender.send(100,[{'name':'left_wrist','x':1.,'y':.4,'z':2.,'conf':.8}])
    got=json.loads(listener.recv(65536))
    second=sender.send(101,[])
    listener.recv(65536); listener.close(); sender.close()
    assert second['frame']==msg['frame']+1
    assert got==msg and validate_message(msg)
    assert msg['space']=='room' and msg['source']=='mediapipe-stereo' and msg['frame']==0
    with pytest.raises(ValueError): validate_message({**msg,'joints':[{'name':'bad','x':0,'y':0,'z':0,'conf':1}]})
    with pytest.raises(ValueError): validate_message({**msg,'joints':[{**msg['joints'][0],'conf':1.5}]})

def test_synthetic_end_to_end_udp():
    a=camera((-.5,2,-3)); b=camera((3,2,-1))
    pairer=Pairer(17_000_000); tracker=JointTracker(K,a,b)
    listener=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); listener.bind(('127.0.0.1',0)); listener.settimeout(1)
    sender=PoseSender(('127.0.0.1',listener.getsockname()[1]))
    errors=[]
    for n in range(20):
        moving=np.array([.02*n,.05*np.sin(n/4),.01*n])
        skeleton={'pelvis':np.array([.8,1.,.7])+moving,
                  'left_wrist':np.array([.4,1.4,.8])+moving,
                  'right_ankle':np.array([1.,.1,.7])+moving}
        t=1_000_000_000+n*33_000_000
        view_a={name:(project([p],*a)[0],.9) for name,p in skeleton.items()}
        view_b={name:(project([p],*b)[0],.8) for name,p in skeleton.items()}
        assert pairer.push('a',(t,view_a))==[]
        for aa,bb,skew in pairer.push('b',(t+3_000_000,view_b)):
            joints=[tracker.update(name,*aa[1][name],*bb[1][name],t) for name in skeleton]
            sender.send(t,joints)
            got=json.loads(listener.recv(65536))
            assert got['frame']==n and got['t_capture_ns']==t and len(got['joints'])==3
            for joint in got['joints']:
                assert joint['conf']==.8
                errors.append(np.linalg.norm(np.array([joint[k] for k in ('x','y','z')])-skeleton[joint['name']]))
    sender.close(); listener.close()
    assert max(errors)<1e-6
    print(f'synthetic end-to-end max joint error: {max(errors):.9f} m')


def test_bone_variation_and_mark_error(tmp_path):
    sys.path.insert(0,str(Path(__file__).resolve().parents[2] / 'sensing'))
    from analyze import bone_variation,mark_errors
    rows=[{'t':i*1_000_000_000,'joints':{'left_elbow':(0,1,0),'left_wrist':(1,1,0),'left_ankle':(0,0,0),'right_ankle':(0,0,0)}} for i in range(3)]
    assert bone_variation(rows,'left_elbow','left_wrist')==0
    marks=tmp_path/'windows.csv'; marks.write_text('mark,x,z,start_s,end_s\n0,0,0,0,2\n')
    assert mark_errors(rows,marks)==[('0',0.)]
