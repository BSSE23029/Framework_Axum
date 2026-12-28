select t.typname::text as "name!", e.enumlabel::text as "label!", l.language as "language?",
       coalesce(tr.body, e.enumlabel::text) as "text?"
from pg_type t
join pg_enum e on e.enumtypid = t.oid
left join unnest($2::text[]) as l(language) on true
left join translations tr on tr.tenant_id = $1 and tr.entity = 'enum:' || t.typname and tr.key = e.enumlabel::text
  and tr.field = 'name' and tr.language = l.language
order by t.typname, e.enumsortorder
