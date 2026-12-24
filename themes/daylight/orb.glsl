// A sunrise printed in a few flat inks. The uniforms are described in docs/themes.md.
float grain(vec2 p) {
  vec3 q = fract(p.xyx * vec3(.1031, .1030, .0973));
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
// The sky around the sun: from the lightest ink to the deepest one.
vec3 ink(float r) {
  vec3 deep = mix(violet, core, .34);
  vec3 c = mix(pearl, ice, smoothstep(.22, .52, r));
  c = mix(c, lilac, smoothstep(.5, .86, r));
  c = mix(c, violet, smoothstep(.8, 1.2, r));
  return mix(c, deep, smoothstep(1.2, 1.75, r));
}
void main() {
  vec2 at = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y);
  vec2 p = (at - center) / radius;
  float px = 1.3 / radius;
  float grow = smoothstep(0., .55, opening);
  float d = length(p) / mix(.86, 1., grow);

  // The sun comes up from behind the hills while the window appears.
  float up = smoothstep(.1, 1., opening);
  vec2 sun = vec2(0., mix(.95, .06, up) - .05 * flow + .012 * sin(clock * .5));
  vec2 q = p - sun;
  float turn = atan(q.y, q.x);
  float r = length(q) * (1. + (.012 + .03 * listen) * sin(turn * 6. + clock * .7));

  // Rings leave the sun one after another. A ring keeps its edge sharp, and its
  // colour depends on how far it has gone.
  float step = 6.2, run = clock * .42;
  float ring = r * step - run;
  float edge = smoothstep(0., px * step, fract(ring));
  float near = (floor(ring) + .5 + run) / step;
  vec3 c = mix(ink(near - 1. / step), ink(near), edge);
  float disc = .235 + .012 * sin(clock * .9) + .02 * listen;
  c = mix(pearl, c, smoothstep(disc, disc + px, length(q)));

  // Three hills. They sway when Talking hears a voice.
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float x = p.x * (1.5 + .5 * k) + clock * (.10 + .06 * k) * (mod(k, 2.) * 2. - 1.);
    float hill = .30 + .20 * k
      + (.085 + .05 * listen) * sin(x * 1.6 + k * 2.1)
      + (.03 + .05 * listen) * sin(x * 3.7 - clock * .3 + k);
    vec3 tone = i == 0 ? mix(violet, core, .22) : i == 1 ? mix(violet, core, .62) : core;
    float land = smoothstep(hill, hill + px, p.y);
    c = mix(c, tone, land);
    // The side of a hill that faces the sun.
    float lit = land * (1. - smoothstep(hill + .018, hill + .018 + px, p.y));
    c = mix(c, mix(ice, tone, .25 + .3 * k), lit * smoothstep(.85, .1, abs(p.x)));
  }
  c *= .965 + .07 * grain(floor(gl_FragCoord.xy / 1.5));

  float body = 1. - smoothstep(1. - px, 1., d);
  float line = smoothstep(1. - .014 - px, 1. - .014, d);
  c = mix(c, core, line);
  // The shadow has no blur, like that of the command field.
  vec2 s = p - vec2(.05);
  float shade = (1. - smoothstep(1. - px, 1., length(s))) * grow;
  float a = max(body, shade) * smoothstep(0., .12, opening);
  color = vec4(mix(violet, c, body) * a, a);
}
