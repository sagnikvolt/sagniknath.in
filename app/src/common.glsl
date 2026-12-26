uniform vec3 uSun, uZen, uHor, uGlow, uBeam, uEye;
uniform float uNight, uTime, uQuiet, uHaze;

float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * .1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
}
float fbm(vec2 p) {
  float s = 0., a = .5;
  for (int i = 0; i < 5; i++) { s += a * noise(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p; a *= .5; }
  return s;
}
/* clear air in a direction, without clouds or the sun's disc */
vec3 sky(vec3 d) {
  float y = max(d.y, 0.);
  vec3 c = mix(uHor, uZen, 1. - exp(-y * 4.2));
  float toward = dot(normalize(d.xz + 1e-5), normalize(uSun.xz + 1e-5)) * .5 + .5;
  c = mix(c, uGlow, pow(toward, 5.) * exp(-y * 7.) * .92);
  float m = max(dot(d, uSun), 0.);
  c += uBeam * (pow(m, 12.) * .07 + pow(m, 90.) * .16 + pow(m, 900.) * .8);
  return c;
}
/* the haze between the eye and a point */
vec3 air(vec3 c, vec3 p) {
  vec3 v = p - uEye;
  float far = length(v);
  vec3 d = normalize(vec3(v.x, .02 * far, v.z));
  return mix(c, sky(d), 1. - exp(-far * uHaze));
}
vec4 finish(vec3 c, float a) {
  // darker for reading, and richer, or a dimmed day turns grey
  c = max(mix(vec3(dot(c, vec3(.21, .72, .07))), c, 1. + .55 * uQuiet), 0.) * mix(1., .22, uQuiet);
  c = mix(c, .7 + .3 * (1. - exp(-(c - .7) / .3)), step(.7, c));
  c = pow(max(c, 0.), vec3(1. / 2.2));
  return vec4(c + (hash(gl_FragCoord.xy + fract(uTime) * 61.) - .5) / 160., a);
}
