Feature: Preserve a preferred checkout while reviewing old projects
  As a developer with several copies of the same repository
  I want to mark the copy I keep and see what each action frees
  So that I tidy old copies without losing the one that matters

  Scenario: Retain a keeper across restarts
    Given two independent checkouts share an origin
    When a developer designates one checkout as the keeper
    Then the designation survives a restart
    And that checkout is blocked from removal

  Scenario: A keeper changes after review
    Given a developer reviewed a redundant checkout for quarantine
    When that checkout becomes the keeper
    Then the previous confirmation cannot move it

  Scenario: An old checkout lacks commit history
    Given a checkout has no commits and no dated source files
    When its folder date predates the inactivity threshold
    Then it appears as an older candidate with limited evidence
    And no human activity is inferred

  @wip
  Scenario: Check storage after archiving
    Given a developer archived a project
    When the archive finishes
    Then the result shows the space reclaimed and the size of the ZIP separately

  Scenario: Select duplicate projects around a keeper
    Given a developer has designated one of three independent copies as the keeper
    When the developer selects the group
    Then only the two remaining copies are checked
    And no action has been approved

  Scenario: Look for standalone programming projects
    Given a root contains an Eclipse project, Python projects and loose files
    When the developer enables folder discovery and refreshes
    Then the catalog includes the standalone programming projects
    And the loose files do not generate a project

  Scenario: Archive a draft before its first Git commit
    Given a new repository contains untracked source before its first commit
    When the developer archives it and restores the ZIP to a separate location
    Then the restored source files match the draft

  @pa_7_2 @wip
  Scenario: Know what archiving will do to the drive
    Given the archive folder is on the project's drive
    When a developer reviews an archive
    Then the review estimates the space freed after the ZIP is written
    And the folders left out of the ZIP count toward the space freed
