// A: Set Subsurf levels to 50 (integer hard limit)
const mod = D.objects.get('Box').modifiers.get('Subsurf');
mod.levels = 50;
return {after_write: mod.levels};
