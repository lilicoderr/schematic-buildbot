/* Narrow C surface over cubiomes, so no cubiomes struct layout is mirrored in Rust. */
#include <stdint.h>
#include <stdlib.h>
#include "finders.h"
#include "util.h"

typedef struct { Generator g; int ready; } McsWorld;

/* Structure codes shared with src/ffi.rs. */
static int mcs_stype(int code)
{
    switch (code) {
    case 0: return Village;
    case 1: return Ruined_Portal;
    case 2: return Ruined_Portal_N;
    case 3: return Fortress;
    case 4: return Bastion;
    default: return -1;
    }
}

/* Version codes shared with src/ffi.rs. */
static int mcs_mc(int code)
{
    switch (code) {
    case 0: return MC_1_20_6;
    case 1: return MC_1_21_1;
    case 2: return MC_1_21_WD;
    default: return MC_UNDEF;
    }
}

McsWorld *mcs_new(int version, int dim, uint64_t seed)
{
    int mc = mcs_mc(version);
    if (mc == MC_UNDEF || (dim != DIM_OVERWORLD && dim != DIM_NETHER))
        return NULL;
    McsWorld *w = (McsWorld *)calloc(1, sizeof(McsWorld));
    if (!w)
        return NULL;
    setupGenerator(&w->g, mc, 0);
    applySeed(&w->g, dim, seed);
    return w;
}

void mcs_free(McsWorld *w) { free(w); }

/* Biome at quart coordinates (block >> 2). */
int mcs_biome_at_quart(const McsWorld *w, int qx, int qy, int qz)
{
    return getBiomeAt(&w->g, 4, qx, qy, qz);
}

const char *mcs_biome_name(int version, int id) { return biome2str(mcs_mc(version), id); }

/* Region edge in chunks, or 0 if this version has no such structure. */
int mcs_region_chunks(int version, int code)
{
    StructureConfig c;
    int st = mcs_stype(code);
    if (st < 0 || !getStructureConfig(st, mcs_mc(version), &c))
        return 0;
    return c.regionSize;
}

/* 1 = the structure generates in this region; its position is written to x/z. */
int mcs_structure_in_region(McsWorld *w, int code, int reg_x, int reg_z, int *x, int *z)
{
    int st = mcs_stype(code);
    Pos p;
    if (st < 0 || !getStructurePos(st, w->g.mc, w->g.seed, reg_x, reg_z, &p))
        return 0;
    if (!isViableStructurePos(st, &w->g, p.x, p.z, 0))
        return 0;
    if (!isViableStructureTerrain(st, &w->g, p.x, p.z))
        return 0;
    *x = p.x;
    *z = p.z;
    return 1;
}

/* Writes the first n (<= 128) strongholds as x,z pairs; returns how many. */
int mcs_strongholds(McsWorld *w, int *xz, int n)
{
    StrongholdIter it;
    int i;
    if (w->g.dim != DIM_OVERWORLD || n > 128)
        return 0;
    initFirstStronghold(&it, w->g.mc, w->g.seed);
    for (i = 0; i < n; i++) {
        int left = nextStronghold(&it, &w->g);
        /* cubiomes gives the staircase (chunk +4); /locate prints the chunk corner */
        xz[2 * i] = it.pos.x - 4;
        xz[2 * i + 1] = it.pos.z - 4;
        if (left <= 0)
            return i + 1;
    }
    return i;
}
