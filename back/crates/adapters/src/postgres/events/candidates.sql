WITH RECURSIVE incoming AS MATERIALIZED (
    SELECT izvod.story_heading(title, body) AS heading FROM izvod.materials WHERE channel_id = $1 AND id = $2
), neighbors(event_id, id, distance, picked) AS (
    SELECT NULL::bigint, NULL::bigint, NULL::real, '{}'::bigint[]
    UNION ALL
    SELECT hit.event_id, hit.id, hit.distance, picked || hit.event_id
    FROM neighbors CROSS JOIN incoming CROSS JOIN LATERAL (
        SELECT m.event_id, m.id, izvod.story_heading(m.title, m.body) <-> incoming.heading AS distance
        FROM izvod.materials m
        WHERE m.channel_id = $1 AND m.event_id IS NOT NULL AND incoming.heading <> ''
          AND izvod.story_heading(m.title, m.body) % incoming.heading AND NOT (m.event_id = ANY(picked))
        ORDER BY distance, m.id DESC LIMIT 1
    ) hit
    WHERE cardinality(picked) < $3
), recent AS (
    SELECT id FROM izvod.events WHERE channel_id = $1 AND merged_into IS NULL ORDER BY id DESC LIMIT $3
), ranked AS (
    SELECT event_id, id, distance FROM neighbors WHERE event_id IS NOT NULL
    UNION ALL
    SELECT recent.id, member.id, 2::real FROM recent CROSS JOIN LATERAL (
        SELECT id FROM izvod.materials WHERE channel_id = $1 AND event_id = recent.id ORDER BY id DESC LIMIT 1
    ) member
), representatives AS (
    SELECT DISTINCT ON (event_id) event_id, id, distance FROM ranked ORDER BY event_id, distance, id DESC
)
SELECT event_id, id FROM representatives ORDER BY distance, id DESC LIMIT $3
