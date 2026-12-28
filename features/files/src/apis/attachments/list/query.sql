select r.id, r.attachment_id, a.file_name, a.content_type, a.size_bytes, r.created_at, null::text as url
from record_attachments r join attachments a on a.id = r.attachment_id and a.tenant_id = r.tenant_id
where r.tenant_id = $1 and r.record_table = $2 and r.record_id = $3 order by r.id
