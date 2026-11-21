struct Camera { view_proj: mat4x4<f32>, viewport: vec2<f32>, _pad: vec2<f32>, dot_style: vec4<f32> }
struct Dot { rest: vec4<f32>, pos: vec4<f32>, vel: vec4<f32> }
struct Line { @location(0) pos: vec4<f32>, @location(1) color: vec4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> dots: array<Dot>;
struct VOut { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32>, @location(1) local: vec2<f32> }
const CORNERS: array<vec2<f32>,6> = array<vec2<f32>,6>(vec2<f32>(-1.0,-1.0),vec2<f32>(1.0,-1.0),vec2<f32>(-1.0,1.0),vec2<f32>(-1.0,1.0),vec2<f32>(1.0,-1.0),vec2<f32>(1.0,1.0));
@vertex fn dot_vertex(@builtin(instance_index) idx:u32, @builtin(vertex_index) vid:u32) -> VOut {
    let d=dots[idx];
    let clip=camera.view_proj*vec4<f32>(d.pos.xyz,1.0);
    let displacement=length(d.pos.xyz-d.rest.xyz);
    let hot=clamp(displacement/0.35,0.0,1.0);
    let size=clamp(camera.dot_style.y*44.0/max(clip.w,1.0),0.8,10.0);
    let corner=CORNERS[vid];
    // Stable screen-space dither breaks interference between projected grid layers.
    let jx=fract(sin(f32(idx)*12.9898)*43758.5453)-0.5;
    let jy=fract(sin(f32(idx)*78.233)*17319.381)-0.5;
    let jitter=vec2<f32>(jx,jy)*5.0;
    var out:VOut;
    out.position=clip+vec4<f32>((corner*size+jitter)*2.0/camera.viewport*clip.w,0.0,0.0);
    out.local=corner;
    let near=clamp(10.0/max(clip.w,1.0),0.55,1.35);
    out.color=vec4<f32>(mix(vec3<f32>(0.25,0.62,0.89),vec3<f32>(1.0,0.34,0.18),hot)*near,clamp(camera.dot_style.x*exp(-0.9*max(clip.w-8.0,0.0))+0.85*hot*hot*near,0.0,1.0)*mix(1.0,0.16,camera.dot_style.z));
    return out;
}
@fragment fn dot_fragment(input:VOut)->@location(0) vec4<f32> {
    let r=length(input.local);
    if r>1.0 {discard;}
    return vec4<f32>(input.color.rgb*(1.0-0.32*r*r),input.color.a*(1.0-smoothstep(0.65,1.0,r)));
}
struct LOut { @builtin(position) position:vec4<f32>, @location(0) color:vec4<f32> }
@vertex fn line_vertex(input:Line)->LOut {
    var out:LOut;
    out.position=camera.view_proj*vec4<f32>(input.pos.xyz,1.0);
    out.color=input.color;
    return out;
}
@fragment fn line_fragment(input:LOut)->@location(0) vec4<f32> { return input.color; }
struct MeshIn { @location(0) pos: vec4<f32>, @location(1) normal: vec4<f32> }
struct MeshOut { @builtin(position) position: vec4<f32>, @location(0) normal: vec3<f32> }
@vertex fn mesh_vertex(input:MeshIn)->MeshOut {
    var out:MeshOut;
    out.position=camera.view_proj*vec4<f32>(input.pos.xyz,1.0);
    out.normal=input.normal.xyz;
    return out;
}
@fragment fn mesh_fragment(input:MeshOut)->@location(0) vec4<f32> {
    let light=normalize(vec3<f32>(0.4,0.8,0.5));
    let shade=0.42+0.58*max(dot(normalize(input.normal),light),0.0);
    return vec4<f32>(vec3<f32>(0.16,0.72,0.88)*shade,0.94);
}
