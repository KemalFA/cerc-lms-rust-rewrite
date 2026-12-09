use chrono::NaiveDateTime;

use crate::enums::{CurriculumStatus, Division, Role, UserStatus};
use crate::models::AuthUser;

pub fn check_role(user: &AuthUser, required: Role) -> bool {
    user.role.level() >= required.level()
}

pub fn check_division_access(user: &AuthUser, target_division: Division) -> bool {
    if user.role == Role::Admin {
        return true;
    }
    user.division == Some(target_division)
}

pub fn can_manage_course(user: &AuthUser, course_division: Division) -> bool {
    check_role(user, Role::Mentor) && check_division_access(user, course_division)
}

pub fn is_actively_banned(user: &AuthUser, now: NaiveDateTime) -> bool {
    if !user.banned {
        return false;
    }
    match user.ban_expires {
        None => true,
        Some(expires) => expires > now,
    }
}

pub fn is_rejected_or_archived(user: &AuthUser, now: NaiveDateTime) -> bool {
    is_actively_banned(user, now)
        || matches!(user.status, UserStatus::Rejected | UserStatus::Archived)
}

pub fn is_pending_verification(user: &AuthUser) -> bool {
    user.status != UserStatus::Verified || user.role == Role::Guest
}

pub fn needs_curriculum_selection(user: &AuthUser) -> bool {
    let is_regular = !matches!(user.role, Role::Admin | Role::Mentor);
    if !is_regular {
        return false;
    }
    user.selected_curriculum_id.is_none()
        || user.selected_curriculum_status != Some(CurriculumStatus::Active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::UserCurriculumStatus;

    fn sample_user(role: Role, status: UserStatus, division: Option<Division>) -> AuthUser {
        AuthUser {
            id: "u1".to_string(),
            name: "Ada Lovelace".to_string(),
            email: "ada@example.com".to_string(),
            email_verified: false,
            image: None,
            role,
            division,
            status,
            nim: Some("211201220001".to_string()),
            generation: Some(2024),
            banned: false,
            ban_reason: None,
            ban_expires: None,
            selected_curriculum_id: Some("c1".to_string()),
            selected_curriculum_status: Some(CurriculumStatus::Active),
            curriculum_status: UserCurriculumStatus::InProgress,
            total_points: 0,
        }
    }

    #[test]
    fn role_hierarchy_matches_nextjs_levels() {
        let member = sample_user(Role::Member, UserStatus::Verified, Some(Division::Software));
        assert!(check_role(&member, Role::Guest));
        assert!(check_role(&member, Role::Member));
        assert!(!check_role(&member, Role::Mentor));

        let admin = sample_user(Role::Admin, UserStatus::Verified, None);
        assert!(can_manage_course(&admin, Division::Embedded));
    }
}
