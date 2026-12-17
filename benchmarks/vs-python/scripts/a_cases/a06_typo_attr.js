// A: Assign to a misspelt property (ob.locaton)
const ob = D.objects.get('Box');
ob.locaton = [1.0, 2.0, 3.0];
return {after_write: Array.from(ob.location)};
