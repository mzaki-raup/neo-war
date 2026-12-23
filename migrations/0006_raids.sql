-- Raids: a third mission for a march, and reports read by the defender too.
ALTER TABLE marches DROP CONSTRAINT marches_mission_check;
ALTER TABLE marches ADD CONSTRAINT marches_mission_check
    CHECK (mission IN ('attack_pirates', 'gather', 'raid'));

CREATE INDEX battle_reports_defender ON battle_reports (defender_id, id DESC)
    WHERE defender_id IS NOT NULL;
