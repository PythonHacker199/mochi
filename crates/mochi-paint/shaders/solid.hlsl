// Solid things in a photo studio: a key light with a soft shadow, a rim light, and two
// large lamps that shiny surfaces reflect. Colours are worked out in linear light.
//
// After a change: cargo run -p mochi-paint --example shaders

#pragma pack_matrix(row_major)

cbuffer Frame : register(b0)
{
    float4x4 view;        // world to screen
    float4x4 lamp;        // world to the picture of the key light
    float4 eye;           // place of the camera; w: how much light comes from everywhere
    float4 key;           // where the key light is; w: its strength
    float4 key_color;     // w: strength of the rim light
    float4 rim;           // where the rim light is; w: exposure
    float4 sky;           // colour of the room above; w: strength of the shadow on the floor
    float4 ground;        // and below; w: softness of shadows
    float4 depth;         // where things begin to fade with distance, where they are gone
};

cbuffer Thing : register(b1)
{
    float4x4 world;
    float4x4 turn;
    float4 color;         // linear; w: opacity
    float4 look;          // metal, rough, how much of the picture, grooves
    float4 extra;         // 1: only catches shadows; mirrored below the floor; light of its own; floor
};

Texture2D picture : register(t0);
Texture2D shadows : register(t1);
SamplerState smooth_at : register(s0);
SamplerComparisonState nearer : register(s1);

struct Corner
{
    float3 at : POSITION;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD;
};

struct Point
{
    float4 place : SV_POSITION;
    float3 at : AT;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD;
};

Point corner(Corner c)
{
    Point p;
    float4 at = mul(float4(c.at, 1), world);
    p.at = at.xyz;
    p.place = mul(at, view);
    p.normal = mul(float4(c.normal, 0), turn).xyz;
    p.uv = c.uv;
    return p;
}

float4 corner_lamp(Corner c) : SV_POSITION
{
    return mul(mul(float4(c.at, 1), world), lamp);
}

static const float PI = 3.14159265;

// A lamp with straight edges, as seen in a mirror. Rough surfaces blur it.
float panel(float3 dir, float3 middle, float3 up, float2 size, float blur)
{
    float3 z = normalize(middle);
    float3 x = normalize(cross(up, z));
    float3 y = cross(z, x);
    float ahead = dot(dir, z);
    if (ahead <= 0.02) return 0;
    float2 on = float2(dot(dir, x), dot(dir, y)) / ahead;
    float edge = 0.03 + blur * 1.1;
    float2 inside = smoothstep(size + edge, size - edge, abs(on));
    // A blurred lamp is larger and darker.
    float fade = (size.x * size.y) / ((size.x + blur * 0.7) * (size.y + blur * 0.7));
    return inside.x * inside.y * fade;
}

float3 room(float3 dir, float rough)
{
    float up = smoothstep(-0.55 - rough * 0.4, 0.75 + rough * 0.4, dir.y);
    float3 light = lerp(ground.rgb, sky.rgb, up);
    float3 lamps = key_color.rgb * panel(dir, key.xyz, float3(0, 1, 0.01), float2(0.62, 0.42), rough) * 5.5;
    lamps += key_color.rgb * panel(dir, float3(-key.x * 1.6, 0.25, 0.55), float3(0, 1, 0), float2(0.10, 1.5), rough) * 3.0;
    lamps += panel(dir, float3(0.1, 1.0, -0.35), float3(0, 0, 1), float2(1.4, 0.16), rough) * 1.6;
    // A wide lamp over the camera. Flat metal shows it as a slow change from light to dark.
    lamps += key_color.rgb * panel(dir, float3(-0.30, 0.42, 1), float3(0, 1, 0), float2(0.75, 0.24), rough) * 2.0 * saturate(1 - rough * 1.6);
    return light + lamps;
}

float lit(float3 at, float2 seed)
{
    float4 p = mul(float4(at, 1), lamp);
    float2 uv = p.xy * float2(0.5, -0.5) + 0.5;
    if (any(uv < 0) || any(uv > 1)) return 1;
    float turnby = frac(sin(dot(seed, float2(12.9898, 78.233))) * 43758.5453) * 2 * PI;
    float s = sin(turnby), c = cos(turnby);
    float sum = 0;
    [unroll] for (int i = 0; i < 16; i++)
    {
        // A spiral of sixteen looks around the place.
        float far = sqrt((i + 0.5) / 16.0) * ground.w;
        float a = i * 2.399963;
        float2 off = float2(cos(a), sin(a)) * far;
        off = float2(off.x * c - off.y * s, off.x * s + off.y * c);
        sum += shadows.SampleCmpLevelZero(nearer, uv + off, p.z - 0.0022 - ground.w * 0.10);
    }
    return sum / 16;
}

float3 film(float3 light)
{
    // Bright places keep their colour and never tear.
    light *= rim.w;
    float3 toned = saturate((light * (2.51 * light + 0.03)) / (light * (2.43 * light + 0.59) + 0.14));
    return pow(toned, 1 / 2.2);
}

float4 paint(Point p) : SV_TARGET
{
    float near = 1;
    float away = distance(p.at, eye.xyz);
    if (depth.y > depth.x) near = saturate((depth.y - away) / (depth.y - depth.x));
    if (extra.x > 0.5)
    {
        // The floor is not there; only the shadow on it is.
        float dark = (1 - lit(p.at, p.place.xy)) * sky.w;
        float2 far = p.uv * 2 - 1;
        dark *= saturate(1.0 - dot(far, far));
        return float4(0, 0, 0, dark * near);
    }
    float3 n = normalize(p.normal);
    float3 v = normalize(eye.xyz - p.at);
    if (dot(n, v) < 0) n = -n;
    float rough = clamp(look.y, 0.05, 1);
    float3 base = color.rgb;
    float solid = color.a;
    if (look.z > 0)
    {
        float4 own = picture.Sample(smooth_at, p.uv);
        base = lerp(base, pow(abs(own.rgb), 2.2), look.z);
    }
    float3 along = 0;
    float grooved = 0;
    if (look.w > 0)
    {
        // The grooves of a record: rings around the middle of the thing.
        float3 middle = world[3].xyz;
        float3 out_ = p.at - middle;
        out_ -= n * dot(out_, n);
        float r = length(p.uv - 0.5) * 2;
        float3 outwards = normalize(out_ + 1e-5);
        along = cross(n, outwards);
        // The gaps between songs, and the label in the middle, are smooth.
        float turn_ = r * 5.3 + 0.7, thin = max(fwidth(turn_), 1e-4);
        float gap = saturate((0.012 - abs(frac(turn_) - 0.5)) / thin + 0.5) * min(1, 0.03 / thin);
        grooved = (1 - gap) * step(0.37, r) * step(r, 0.97);
        n = normalize(n + outwards * sin(r * look.w) * 0.05 * grooved);
    }
    if (look.w < 0)
    {
        // Lines of the same height, as on a map.
        float high = p.at.y * -look.w;
        float line_ = 1 - saturate(abs(frac(high + 0.5) - 0.5) / max(fwidth(high), 1e-4) - 0.2);
        base = lerp(base, saturate(base * 3.2 + 0.06), line_ * 0.85);
    }
    float metal = look.x;
    float3 l = normalize(key.xyz);
    float nl = saturate(dot(n, l));
    float nv = max(dot(n, v), 0.02);
    float shade = nl > 0 ? lit(p.at + n * away * 0.004, p.place.xy) : 0;
    float3 mirror = lerp(float3(0.04, 0.04, 0.04), base, metal);

    // The highlight of the key light.
    float3 h = normalize(l + v);
    float nh = saturate(dot(n, h)), vh = saturate(dot(v, h));
    float a = rough * rough, a2 = a * a;
    float d = a2 / max(PI * pow(nh * nh * (a2 - 1) + 1, 2), 1e-4);
    float k = (rough + 1) * (rough + 1) / 8;
    float g = 1 / max((nl * (1 - k) + k) * (nv * (1 - k) + k), 1e-3) * 0.25;
    float3 f = mirror + (1 - mirror) * pow(1 - vh, 5);
    float3 light = (base * (1 - metal) / PI + min(d * g, 6) * f) * key_color.rgb * key.w * nl * shade;

    if (grooved > 0)
    {
        // Light spreads across the grooves, and makes the two bright fans of a record.
        float3 l2 = normalize(float3(-key.x * 1.6, 0.25, 0.55));
        float3 h2 = normalize(l2 + v);
        float fan = pow(saturate(1 - pow(dot(along, h), 2)), 90) + 0.5 * pow(saturate(1 - pow(dot(along, h2), 2)), 60);
        light += key_color.rgb * fan * grooved * 0.34 * (0.4 + 0.6 * shade);
    }

    // The room around it.
    float closed = 0.55 + 0.45 * saturate(n.y * 0.5 + 0.5);
    light += base * (1 - metal) * room(n, 1) * eye.w * closed;
    float3 fr = mirror + (max(1 - rough, mirror) - mirror) * pow(1 - nv, 5);
    float hidden = lerp(1, 0.45 + 0.55 * shade, 0.6);
    light += room(reflect(-v, n), rough) * fr * hidden * (0.30 + 0.70 * metal + 0.25 * (1 - rough)) * (0.5 + eye.w);

    // A thin light from behind separates it from the ground.
    float back = pow(saturate(1 - nv), 3) * saturate(dot(n, normalize(rim.xyz)) * 0.7 + 0.3);
    light += key_color.rgb * back * key_color.w * lerp(float3(1, 1, 1), base, metal);
    light += base * extra.z;

    if (extra.y > 0.5)
    {
        // Seen in the floor: weaker the further it is from it.
        solid *= saturate(1 - (extra.w - p.at.y) * 0.9) * 0.34;
        if (p.at.y > extra.w) discard;
    }
    solid *= near;
    return float4(film(light) * solid, solid);
}
