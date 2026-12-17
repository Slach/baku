// A: Rename an object to a name that is already taken
const ob = D.objects.get('Box');
ob.name = 'Target';
return {after_write: ob.name, objects: D.objects.keys().sort()};
