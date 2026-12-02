use meloet_protocol::AutomationCommand;

use super::*;

impl Model {
    pub(super) fn automation_command(
        &mut self,
        command: AutomationCommand,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            AutomationCommand::AddLane { home, target } => {
                self.play.add_lane(home, target, effects)
            }
            AutomationCommand::DeleteLane { home, target } => {
                self.play.delete_lane(home, target, effects);
            }
            AutomationCommand::FoldLane {
                home,
                target,
                folded,
            } => self.play.fold_lane(home, target, folded),
            AutomationCommand::AddAutoPoint { lane, tick, value } => {
                self.play.add_auto_point(lane, tick, value, effects);
            }
            AutomationCommand::MoveAutoPoints {
                lane,
                points,
                d_tick,
                d_value,
            } => self
                .play
                .move_auto_points(lane, &points, d_tick, d_value, effects),
            AutomationCommand::DeleteAutoPoints { lane, points } => {
                self.play.delete_auto_points(lane, &points, effects);
            }
            AutomationCommand::SetAutoCurve { lane, point, curve } => {
                self.play.set_auto_curve(lane, point, curve, effects);
            }
            AutomationCommand::InsertAutoShape {
                lane,
                shape,
                start,
                end,
                rate,
                from,
                to,
            } => self
                .play
                .insert_auto_shape(lane, shape, (start, end), rate, (from, to), effects),
            AutomationCommand::ScaleAutoPoints {
                lane,
                points,
                pivot,
                factor,
            } => self
                .play
                .scale_auto_points(lane, &points, pivot, factor, effects),
            AutomationCommand::SelectAutoPoints { lane, points } => {
                self.play.select_auto_points(lane, points);
            }
            AutomationCommand::SetLaneWrite { home, target, on } => {
                self.play.set_lane_write(home, target, on);
            }
            AutomationCommand::RestoreLane { home, target } => {
                self.say(|p| p.restore_lane(home, target, effects));
            }
            AutomationCommand::AddFadeOut { bars } => {
                self.say(|p| p.add_fade_out(bars, effects));
            }
        }
    }
}
