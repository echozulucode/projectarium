Feature: Identify quiet projects without granting cleanup permission
  Scenario: Browse without a blank inspector
    Given a selected project with an open details panel
    When I select another project
    Then the panel stays mounted at the same width
    And no previous README is presented as the new project

  Scenario: Find quiet projects across roots
    Given a folder with old source dates and a recent checkout
    When background checks finish for my activity window
    Then the quiet filter includes the old folder
    And unavailable projects are not counted as quiet
    And I can separately review possible local changes

  Scenario: A keep marker overrides review
    Given a confirmed quarantine selection
    When a .projectarium-keep marker appears in a parent directory
    Then the selected file remains in place
