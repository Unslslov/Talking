// Coordinates are in sphere radii. +Y points down toward the caption.
const vertex = `#version 300 es
void main(){
  vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
  gl_Position=vec4(p*2.-1.,0.,1.);
}`;
/** A shader of a theme gets the same beginning, so it needs only main(). */
const head = `#version 300 es
precision highp float;
uniform vec2 size,center;
uniform float radius,clock,time,opening,flow,listen,plume,headline,day;
uniform vec3 violet,ice,lilac,pearl,core;
out vec4 color;
#line 1
`;
const fragment = `
float sq(float v){return v*v;}
float gauss(float v){return exp(-v*v);}
mat2 rot(float a){float c=cos(a),s=sin(a); return mat2(c,s,-s,c);}
float hash(vec2 p){
  vec3 p3=fract(p.xyx*vec3(.1031,.1030,.0973));
  p3+=dot(p3,p3.yzx+33.33);
  return fract((p3.x+p3.y)*p3.z);
}
float noise(vec2 p){
  vec2 i=floor(p),u=fract(p);u=u*u*(3.-2.*u);
  return mix(mix(hash(i),hash(i+vec2(1,0)),u.x),mix(hash(i+vec2(0,1)),hash(i+1.),u.x),u.y);
}
float fbm(vec2 p){
  float n=0.,amp=.54;
  for(int i=0;i<5;i++){
    n+=amp*noise(p);p=rot(.68)*p*2.07+vec2(13.7,5.6);amp*=.49;
  }
  return n;
}
vec3 tint(float x){
 return mix(mix(violet,lilac,.45+.45*sin(x*2.5+clock*.4)),ice,.5+.47*sin(x+listen*.86));
}
// Light refracted through the front, back and swept luminous sheets of the orb.
vec3 glass(vec2 p,float d){
 float z=sqrt(max(0.,1.-d*d));
 vec3 n=vec3(p,z);
 vec2 q=rot(.54+.16*sin(clock*.33))*p*(1.38-.63*z);
 float t=clock;
 vec2 drift=vec2(t*.19,-t*.13);
 vec2 bend=vec2(fbm(q*2.+drift),fbm(q*2.1-drift+6.))-.5;
 q+=bend*(.41+.38*(1.-opening));
 float twist=.67*sin(q.x*2.6+t*.36)+.24*cos(3.*q.y-.51*t);
 q=rot(twist*(1.1-.35*d))*q;
 float f=fbm(q*2.4+.84*bend+drift);
 float g=fbm(q*4.1-1.6*bend-drift);
 float x=q.x;
 float u=q.y+.32*sin(3.1*x-t*.43)+.49*(f-.5)+.095*(g-.5);
 float v=q.y-.33*sin(x*2.75+t*.49+1.4)+.48*(g-.5);
 float h=.49+.46*sin(2.4*x+f*4.+t*.37);
 vec3 c=core+core*vec3(3.148148,1.925926,2.211538)*(.55+f*.7);
 c+=core*vec3(4.444444,2.222222,3.461538)*gauss((v+.12)*3.);
 c+=tint(2.5+4.*v)*(.32+.20*flow)*gauss((u+.09)*3.1);
 c*=.64+.35*z;
 // Bands have a sharp leading edge and a longer translucent tail.
 for(int i=0;i<4;i++){
   float b=float(i);
   float path=mix(u,v,step(1.5,b))+.22*sin(b*2.2+x*1.25+t*.32)+.16*(b-1.45);
   float edge=abs(path);
   float weight=.43+.32*sin(x*3.+t*.48+b*1.73);
   float fine=pow(.5+.5*cos(155.*path+g*2.),5.)*.105;
   float sheet=exp(-edge*6.)*(.23+fine+smoothstep(-.02,.03,path)*.32);
   vec3 col=tint(b*1.7+x*2.9+f*2.);
   c+=weight*(col*(sheet+.58*gauss(path*36.))+pearl*.54*gauss(path*120.));
 }
 float skim=pow(1.-z,1.35);
 float rim=gauss((d-.982)*68.);
 vec3 ref=mix(lilac,ice,smoothstep(-.86,.8,p.x+.32*p.y));
 c+=ref*skim*(.36+.56*f);
 c+=ref*(.34+.42*h)*gauss((d-.923)*15.);
 c+=pearl*rim*(.25+.74*pow(abs(p.x*.84+p.y*.48),4.));
 c+=tint(p.x*3.)*gauss((d-.80-.075*sin(6.*p.y+t*.41))*37.)*.3*h;
 vec3 L=normalize(vec3(-.43,-.75,.54));
 c+=vec3(.81,.8,1.)*pow(max(0.,dot(n,L)),24.)*.40;
 c+=pearl*gauss((p.x+.48)*3.1)*gauss((p.y+.76-.62*sq(p.x+.04))*40.)*.49;
 c+=ice*pow(max(0.,dot(n,normalize(vec3(.64,.62,.34)))),12.)*.55;
 c+=lilac*gauss(p.x*4.)*gauss((p.y-.94)*12.)*(.26+plume*.27);
 c*=.98+.09*flow;
 return c/(.84+.27*c);
}
vec3 vapor(vec2 p){
 float y=clamp((p.y-.74)/(headline-.74),0.,1.35);
 float span=.20+1.58*y*y;
 float warp=fbm(vec2(p.x*1.9,p.y*3.1-clock*.6)+vec2(0.,3.2));
 float x=(p.x+.24*sin(y*5.7-clock*.45)*y+(warp-.5)*.8*y)/span;
 vec2 q=vec2(x*2.3,y*3.4-clock*.63);
 float sw=fbm(q+vec2(.6,warp));
 float f=fbm(q*1.5+3.4*vec2(sw,warp));
 float wisps=gauss((f-.52)*10.)+.65*gauss((f-.62)*21.);
 float density=gauss(x*1.35)*(.06+.31*wisps+.3*sw);
 float edge=gauss((abs(x)-.54-.46*(sw-.5))*6.)*(.13+.42*wisps);
 float fade=smoothstep(.72,1.,p.y)*(1.-smoothstep(.6,1.29,y));
 return tint(2.6-x*1.55+f)*fade*(density+edge)*(.29+plume*.86+.15*flow);
}
void main(){
 float solid=0.;
 vec2 uv=vec2(gl_FragCoord.x,size.y-gl_FragCoord.y);
 vec2 p=(uv-center)/radius;
 float d=length(p);
 float swirl=1.-opening;
 float b=gauss((d-1.)*2.9);
 vec3 aura=mix(violet,ice,.5+.43*sin(p.x*1.4+p.y*1.9+clock*.21));
 vec3 c=aura*((.13+.045*flow)*exp(-d*d*.57)+.115*b+.12*gauss((d-1.)*12.));
 if(p.y>.65 && abs(p.x)<3.7)c+=vapor(p);
 // At launch a softly folded lens condenses, without moving the layout.
 if(d<1.46) {
  vec2 q=p*(1.+.22*swirl);
  q=rot(swirl*(1.8-length(q)))*q;
  q+=swirl*.16*vec2(sin(q.y*4.+clock),cos(q.x*5.-clock));
  float r=length(q);
  if(r<1.16){
   vec3 orb=glass(q,min(r,1.));
   float edge=.008+swirl*.14;
   float a=1.-smoothstep(1.-edge,1.+edge,r);
   c=mix(c,orb,a);
   solid=a;
  }
 }
 c*=smoothstep(0.,.16,opening);
 c*=smoothstep(0.,.15,uv.y/size.y)*(1.-smoothstep(.84,1.,uv.y/size.y));
 c+=(hash(gl_FragCoord.xy)-.5)/255.;
 color=vec4(clamp(c,0.,1.),0.);
 // On a dark window the light also covers what is behind it. On a light one it
 // may only tint, or a glow turns into a dirty shadow.
 float bright=max(color.r,max(color.g,color.b));
 color.a=mix(min(bright*1.5,1.),max(bright,solid*smoothstep(0.,.16,opening)),day);
}`;

let running: WebGLProgram | null = null;
/** Compiles the orb. `fail` gets the reason why a shader does not work. */
export function lens(
  canvas: HTMLCanvasElement,
  look: { colors: number[][]; core: number[]; day: boolean },
  source = "",
  fail: (why: string) => void = console.warn,
) {
  const gl = canvas.getContext("webgl2", {
    alpha: true,
    antialias: false,
    depth: false,
    preserveDrawingBuffer: false,
    powerPreference: "low-power",
  });
  if (!gl) return;
  const program = gl.createProgram()!;
  for (const [type, src] of [
    [gl.VERTEX_SHADER, vertex],
    [
      gl.FRAGMENT_SHADER,
      source.includes("#version") ? source.trim() : head + (source || fragment),
    ],
  ] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      fail(gl.getShaderInfoLog(shader) || "shader");
      return;
    }
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    fail(gl.getProgramInfoLog(program) || "shader");
    return;
  }
  if (running && gl.isProgram(running)) gl.deleteProgram(running);
  running = program;
  gl.useProgram(program);
  const loc = (name: string) => gl.getUniformLocation(program, name);
  const u = {
    size: loc("size"),
    center: loc("center"),
    r: loc("radius"),
    t: loc("clock"),
    time: loc("time"),
    opening: loc("opening"),
    flow: loc("flow"),
    listen: loc("listen"),
    plume: loc("plume"),
    headline: loc("headline"),
  };
  ["violet", "ice", "lilac", "pearl"].forEach((name, i) =>
    gl.uniform3fv(loc(name), look.colors[i]),
  );
  gl.uniform3fv(loc("core"), look.core);
  gl.uniform1f(loc("day"), look.day ? 1 : 0);
  return (
    x: number,
    y: number,
    r: number,
    clock: number,
    time: number,
    opening: number,
    flow: number,
    listen: number,
    plume: number,
    headline: number,
  ) => {
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(u.size, canvas.width, canvas.height);
    gl.uniform2f(u.center, x, y);
    gl.uniform1f(u.r, r);
    gl.uniform1f(u.t, clock);
    gl.uniform1f(u.time, time);
    gl.uniform1f(u.opening, opening);
    gl.uniform1f(u.flow, flow);
    gl.uniform1f(u.listen, listen);
    gl.uniform1f(u.plume, plume);
    gl.uniform1f(u.headline, headline);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}
