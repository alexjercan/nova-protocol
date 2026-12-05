"""Disposable: pinhole projection of the weave menu camera (look_at origin, +Y up)."""
import math
def sub(a,b): return [a[i]-b[i] for i in range(3)]
def dot(a,b): return sum(a[i]*b[i] for i in range(3))
def cross(a,b): return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]
def norm(a): n=math.sqrt(dot(a,a)); return [x/n for x in a]
def proj(P, C, fov_deg, W=1280, H=720, T=(0,0,0)):
    f=norm(sub(T,C)); r=norm(cross(f,[0,1,0])); u=cross(r,f); d=sub(P,C); z=dot(d,f)
    t=math.tan(math.radians(fov_deg)/2)
    return (W/2+dot(d,r)/(z*t)*(H/2), H/2-dot(d,u)/(z*t)*(H/2))
if __name__=='__main__':
    beacons=[(1000,100,0),(33,100,1331),(-1533,100,823),(-1533,100,-823),(33,100,-1331)]
    for fov in (45,):
        print(fov,[tuple(round(v) for v in proj(b,(0,1010,3380),fov)) for b in beacons])
