struct Dot { rest: vec4<f32>, pos: vec4<f32>, vel: vec4<f32> }
struct Capsule { a: vec4<f32>, b: vec4<f32>, va: vec4<f32>, vb: vec4<f32> }
struct Params { dt:f32, sensitivity:f32, stiffness:f32, damping:f32, restitution:f32, mode:u32, count:u32, _pad:u32 }
@group(0) @binding(0) var<storage,read_write> dots: array<Dot>;
@group(0) @binding(1) var<storage,read> capsules: array<Capsule>;
@group(0) @binding(2) var<storage,read> masks: array<u32>;
@group(0) @binding(3) var<uniform> params: Params;
@compute @workgroup_size(256)
fn compute(@builtin(global_invocation_id) id:vec3<u32>) {
    let idx=id.x;
    if idx>=arrayLength(&dots) { return; }
    var d=dots[idx];
    var bits:u32=0xffffffffu;
    if all(d.pos.xyz>=vec3<f32>(0.0)) && all(d.pos.xyz<vec3<f32>(6.0)) {
        let cell=vec3<u32>(d.pos.xyz/0.5);
        bits=masks[cell.x+12u*(cell.y+12u*cell.z)];
    }
    var force=vec3<f32>(0.0);
    while bits!=0u {
        let i=firstTrailingBit(bits);
        bits=bits & (bits-1u);
        if i>=params.count { continue; }
        let c=capsules[i];
        let ab=c.b.xyz-c.a.xyz;
        let ap=d.pos.xyz-c.a.xyz;
        let t=clamp(dot(ap,ab)/max(dot(ab,ab),1e-12),0.0,1.0);
        let nearest=c.a.xyz+ab*t;
        let radius=max(c.a.w,0.0);
        if radius>0.0 {
            let q=clamp(length(d.pos.xyz-nearest)/radius,0.0,1.0);
            let falloff=1.0-q*q*(3.0-2.0*q);
            force += (c.va.xyz+(c.vb.xyz-c.va.xyz)*t)*falloff*params.sensitivity;
        }
    }
    var spring=vec3<f32>(0.0);
    var drag=params.damping;
    if params.mode==0u {
        spring=params.stiffness*(d.rest.xyz-d.pos.xyz);
        drag=drag*(1.0-clamp(params.restitution,0.0,1.0)*0.5);
    }
    d.vel=vec4<f32>(d.vel.xyz+(force+spring-drag*d.vel.xyz)*params.dt,0.0);
    d.pos=vec4<f32>(d.pos.xyz+d.vel.xyz*params.dt,0.0);
    dots[idx]=d;
}
@group(1) @binding(0) var<storage,read> render_dots: array<Dot>;
@vertex fn vertex(@builtin(instance_index) index:u32)->@builtin(position) vec4<f32> {
    let p=render_dots[index].pos.xyz;
    return vec4<f32>((p.x-3.0)/3.0,(p.y-3.0)/3.0,0.0,1.0);
}
@fragment fn fragment()->@location(0) vec4<f32> { return vec4<f32>(0.85,0.9,1.0,1.0); }
