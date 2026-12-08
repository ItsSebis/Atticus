# Atticus

The words used for the Kenwood S-92 rebuild and the measure → design → verify workflow in Atticus.

## Speaker

**Cabinet**:
One physical S-92 enclosure with its drivers, either **Left** or **Right**. The two are mirror images.
_Avoid_: box, speaker (when you mean only one of the pair), enclosure

**Woofer**:
The low-frequency driver (Visaton W 200 S), the bottom one on the baffle.
_Avoid_: bass, subwoofer

**Midrange**:
The middle-band driver (original Kenwood, sealed back). In this 3-way it does not play bass.
_Avoid_: midwoofer, mid-bass, squawker

**Tweeter**:
The high-frequency dome driver (Dayton ND25FA-4).
_Avoid_: HF unit

**Mid A / Mid B**:
Labels for the two physical midrange units. Mid B has the dented dust cap. Neither is tied to a
Cabinet until it is fitted.

**Driver role**:
Woofer, Midrange or Tweeter. The role decides the safety limits and where the driver sits in the crossover.

**Baffle**:
The front face of a Cabinet that the drivers are mounted in.

**Port**:
The bass-reflex tube in the back panel of each Cabinet.
_Avoid_: vent, reflex tube

## Design

**Project**:
One Atticus project folder for the pair: both Cabinets, their measurements and one shared Crossover design.

**Crossover design**:
The passive network for one Cabinet. Both Cabinets use the same design.
_Avoid_: filter, network (alone)

**Reference axis**:
The measurement axis the design is referenced to: the tweeter axis, 0°.

**Listening window**:
The average response over 0°, ±15° and ±30° horizontal and ±10° vertical. This is the main design target.

**Baffle-step compensation**:
The deliberate lift of the bass level that makes up for the loss of radiation into half-space at low
frequencies. Partial (≈ 3 dB) for this project.
_Avoid_: BSC (in UI text)
