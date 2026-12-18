Feature: Assessing project activity
  As a developer
  I want separate evidence for recent edits and repository history
  So that I can judge which projects deserve review

  Scenario: Old local changes
    Given a dormant repository still has staged changes
    When the developer assesses activity
    Then the staged changes remain visible independently of age

  Scenario: Recent copy
    Given a copied project has recent file dates and old commits
    When the developer assesses activity
    Then recent file dates are shown as filesystem observations
    And no recent human activity is inferred

  Scenario: Sparse edits
    Given a project has two source files edited last month and old commits
    When the developer reviews activity for the past six months
    Then the project appears under low activity

  Scenario: Incomplete history
    Given a shallow checkout with no visible recent work
    When the developer assesses activity
    Then limited history prevents a confident dormant rating
