Feature: Reviewing possible cleanup
  As a developer
  I want an explanation of possible cleanup and protected files
  So that I can inspect the impact without changing a checkout

  Scenario: Tracked descendants
    Given a generated directory contains a tracked file
    When the developer reviews build output
    Then the directory is blocked with the tracked path as evidence

  Scenario: Local exclusions
    Given personal ignore rules hide a database
    When the developer reviews Squeaky Clean
    Then the database is preserved with the source of the rule

  Scenario: Ignored reference checkout
    Given a repository rule hides a reference checkout
    When the developer reviews Squeaky Clean
    Then the reference appears separately as blocked

  Scenario: Reviewing several roots
    Given the developer selects projects from different roots
    When the developer reviews ordinary cleanup
    Then the review identifies each checkout and its blockers
    And the projects remain unchanged
