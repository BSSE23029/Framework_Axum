delete from attachments where tenant_id = $1 and id = $2 and (owner_id = $3 or $4) returning id, storage, object_key
