use cerc_domain::{AuthUser, Role};

#[derive(Debug, Clone)]
pub struct NavItem {
    pub title: &'static str,
    pub url: &'static str,
    pub active: bool,
}

/// Shared sidebar/header view context passed into `layouts/app_shell.html`.
#[derive(Debug, Clone)]
pub struct ShellContext {
    pub is_admin_area: bool,
    pub user_name: String,
    pub user_email: String,
    pub user_initials: String,
    pub nav_items: Vec<NavItem>,
}

impl ShellContext {
    pub fn for_dashboard(user: &AuthUser, current_path: &str) -> Self {
        let mut items = vec![
            NavItem {
                title: "Dashboard",
                url: "/dashboard",
                active: current_path == "/dashboard",
            },
            NavItem {
                title: "Curriculum",
                url: "/dashboard/curriculum",
                active: is_prefix_active(current_path, "/dashboard/curriculum"),
            },
            NavItem {
                title: "Submission",
                url: "/dashboard/submission",
                active: is_prefix_active(current_path, "/dashboard/submission"),
            },
            NavItem {
                title: "Leaderboard",
                url: "/dashboard/leaderboard",
                active: current_path == "/dashboard/leaderboard",
            },
        ];

        if user.role == Role::Member {
            items.push(NavItem {
                title: "Division Leaderboard",
                url: "/dashboard/leaderboard/division",
                active: is_prefix_active(current_path, "/dashboard/leaderboard/division"),
            });
        }

        Self {
            is_admin_area: false,
            user_name: display_name(user),
            user_email: user.email.clone(),
            user_initials: user.initials(),
            nav_items: items,
        }
    }

    pub fn for_admin(user: &AuthUser, current_path: &str) -> Self {
        let mut items = vec![
            NavItem {
                title: "Dashboard",
                url: "/admin",
                active: current_path == "/admin",
            },
            NavItem {
                title: "Courses",
                url: "/admin/courses",
                active: is_prefix_active(current_path, "/admin/courses"),
            },
            NavItem {
                title: "Users",
                url: "/admin/users",
                active: is_prefix_active(current_path, "/admin/users"),
            },
        ];

        if user.role == Role::Admin {
            items.push(NavItem {
                title: "Curriculum",
                url: "/admin/curriculum",
                active: is_prefix_active(current_path, "/admin/curriculum"),
            });
        }

        items.push(NavItem {
            title: "Review",
            url: "/admin/review",
            active: is_prefix_active(current_path, "/admin/review"),
        });
        items.push(NavItem {
            title: "Leaderboard",
            url: "/admin/leaderboard",
            active: current_path == "/admin/leaderboard",
        });
        items.push(NavItem {
            title: "Division Leaderboard",
            url: "/admin/leaderboard/division",
            active: is_prefix_active(current_path, "/admin/leaderboard/division"),
        });

        if user.role == Role::Admin {
            items.push(NavItem {
                title: "Logs",
                url: "/admin/logs",
                active: is_prefix_active(current_path, "/admin/logs"),
            });
        }

        Self {
            is_admin_area: true,
            user_name: display_name(user),
            user_email: user.email.clone(),
            user_initials: user.initials(),
            nav_items: items,
        }
    }
}

fn display_name(user: &AuthUser) -> String {
    if !user.name.trim().is_empty() {
        user.name.clone()
    } else {
        user.email
            .split('@')
            .next()
            .unwrap_or("User")
            .to_string()
    }
}

fn is_prefix_active(current_path: &str, url: &str) -> bool {
    current_path == url
        || current_path
            .strip_prefix(url)
            .is_some_and(|rest| rest.starts_with('/'))
}
