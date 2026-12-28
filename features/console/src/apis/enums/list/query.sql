select t.typname::text as "name!", array_agg(e.enumlabel::text order by e.enumsortorder) as "labels!: Vec<String>"
from pg_type t join pg_enum e on e.enumtypid = t.oid
group by t.typname order by t.typname
